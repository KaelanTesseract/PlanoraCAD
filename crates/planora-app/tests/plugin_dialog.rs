//! Beschriebene Dialoge der Plug-ins (Plug-ins Etappe 1, Task 6): Das Plug-in beschreibt Titel
//! und Felder, das Programm zeichnet sie und meldet `changed`, `ok` und `cancel`. Ohne Fenster:
//! Rohereignisse je Bild gegen einen egui-Kontext; die Ende-zu-Ende-Fälle mit den Test-Paketen
//! aus `planora-plugin-host` in eigenen Temp-Fundorten.

mod common;

use common::{Seen, collect_seen, find, join};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::plugin_dialog::{self, DialogEnv, OpenPluginDialog};
use planora_app::plugins::{self, Plugins};
use planora_app::state::{AppState, ModelPick, ModelPickKind, ModelPicked, StandardPlane};
use planora_app::viewport;
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme};
use planora_feature::{Document, FeatureId, ParamScope, ParamUnit, SketchPlane};
use planora_i18n::{DisplayUnit, with_unit};
use planora_math::DVec2;
use planora_plugin_host::EntryState;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_plugin_host::runtime::{
    Column, CommandContext, Dialog, DialogEvent, Field, FieldKind, FieldValue, NumberField,
    OptionItem, PickKind, Picked, Row, Unit,
};
use planora_project::config::Config;
use planora_render::ViewFace;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const HALLO: &str = "planora.beispiel-hallo";
const FAELLE: &str = "planora.test-faelle";
/// Fälle des Befehls `vertrag` von test-faelle (Ziel des Aufrufs; gleiche Namen im Plug-in).
const VERTRAG_DIALOG_AUF: u64 = 2;
const VERTRAG_DIALOG_ZU: u64 = 3;

// ---- Der Dialog allein ----------------------------------------------------------------------

fn feld(id: &str, label_key: &str, kind: FieldKind) -> Field {
    Field {
        id: id.into(),
        label_key: label_key.into(),
        kind,
    }
}

/// Ein Dialog mit allen vier Feldarten.
fn beschreibung() -> Dialog {
    Dialog {
        id: "probe".into(),
        title_key: "probe-titel".into(),
        fields: vec![
            feld("hinweis", "probe-hinweis", FieldKind::Label),
            feld("name", "probe-name", FieldKind::Text(String::new())),
            feld(
                "anzahl",
                "probe-anzahl",
                FieldKind::Number(NumberField {
                    value: 2.5,
                    unit: Unit::None,
                    formula: String::new(),
                }),
            ),
            feld("laut", "probe-laut", FieldKind::Toggle(false)),
        ],
    }
}

/// Die Texte des Probe-Plug-ins: deutsch oder englisch nach der Sprache des Programms.
fn probe_texte(key: &str) -> String {
    let en = planora_i18n::current().id() == "en";
    match (key, en) {
        ("probe-titel", false) => "Probedialog",
        ("probe-titel", true) => "Probe dialog",
        ("probe-hinweis", _) => "Nur ein Hinweis",
        ("probe-name", _) => "Name",
        ("probe-anzahl", false) => "Anzahl",
        ("probe-anzahl", true) => "Count",
        ("probe-laut", false) => "Laut",
        ("probe-laut", true) => "Loud",
        ("probe-breite", _) => "Breite",
        ("probe-winkel", _) => "Winkel",
        ("probe-wahl", _) => "Wahl",
        ("opt-a", _) => "Erste",
        ("opt-b", _) => "Zweite",
        ("probe-knopf", _) => "Seite",
        ("k-x", _) => "Links",
        ("k-y", _) => "Rechts",
        ("probe-tabelle", _) => "Teile",
        ("sp-name", false) => "Bezeichnung",
        ("sp-name", true) => "Designation",
        ("sp-wert", _) => "Wert",
        ("probe-gruppe", _) => "Mehr Optionen",
        ("probe-skizze", _) => "Skizze",
        ("probe-koerper", _) => "Körper",
        _ => key,
    }
    .to_string()
}

fn kontext() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    ctx
}

/// Ein Bild nur mit dem Dialog `d` (ohne Parameter, ohne `model-read`); liefert sein Ereignis
/// und die Texte.
fn dialog_bild(
    ctx: &egui::Context,
    d: &mut OpenPluginDialog,
    events: Vec<Event>,
) -> (Option<DialogEvent>, Vec<Seen>) {
    let scope = ParamScope::default();
    let env = DialogEnv {
        scope: &scope,
        model_read: false,
        sketch_open: false,
        package_dir: None,
    };
    bild_mit(ctx, d, events, &env)
}

/// Wie [`dialog_bild`] mit den Parametern und Rechten aus `env`.
fn bild_mit(
    ctx: &egui::Context,
    d: &mut OpenPluginDialog,
    events: Vec<Event>,
    env: &DialogEnv<'_>,
) -> (Option<DialogEvent>, Vec<Seen>) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        events,
        ..Default::default()
    };
    let mut got = None;
    let out = ctx.run_ui(raw, |ui| {
        got = plugin_dialog::show(ui.ctx(), d, &probe_texte, env)
    });
    let seen = collect_seen(&out.shapes);
    out.drop_without_applying_deltas();
    (got, seen)
}

fn druck(at: Pos2) -> [Vec<Event>; 3] {
    let b = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    [vec![Event::PointerMoved(at)], vec![b(true)], vec![b(false)]]
}

/// Klick an `at` (drei Bilder); gesammelt werden alle Ereignisse des Dialogs.
fn dialog_klick(ctx: &egui::Context, d: &mut OpenPluginDialog, at: Pos2) -> Vec<DialogEvent> {
    druck(at)
        .into_iter()
        .filter_map(|e| dialog_bild(ctx, d, e).0)
        .collect()
}

/// Mitte des Eingabeelements in der Zeile mit der Beschriftung `zeile`: rechte Spalte, gleich
/// hinter der breitesten Beschriftung `labels`; `x` Punkte in die Spalte hinein.
fn spalte(seen: &[Seen], labels: &[&str], zeile: &str, x: f32) -> Pos2 {
    let rechts = labels
        .iter()
        .map(|l| find(seen, l).unwrap_or_else(|| panic!("„{l}“ fehlt: {}", join(seen))))
        .map(|s| s.rect.max.x)
        .fold(f32::MIN, f32::max);
    let y = find(seen, zeile).unwrap().rect.center().y;
    Pos2::new(rechts + 12.0 + x, y)
}

fn taste(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn fields_render_and_ok() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let mut d = OpenPluginDialog::new("planora.probe", beschreibung());
        let (ev, seen) = dialog_bild(&ctx, &mut d, vec![]);
        assert_eq!(ev, None);
        for t in [
            "Probedialog",
            "Nur ein Hinweis",
            "Name",
            "Anzahl",
            "Laut",
            "2,5",
            "OK",
            "Abbrechen",
        ] {
            assert!(find(&seen, t).is_some(), "„{t}“ fehlt: {}", join(&seen));
        }
        let labels = ["Nur ein Hinweis", "Name", "Anzahl", "Laut"];

        // Text: anklicken und tippen meldet `changed`.
        let mut got = dialog_klick(&ctx, &mut d, spalte(&seen, &labels, "Name", 40.0));
        got.extend(dialog_bild(&ctx, &mut d, vec![Event::Text("Dennis".into())]).0);
        assert_eq!(
            got,
            vec![DialogEvent::Changed((
                "name".into(),
                FieldValue::Text("Dennis".into())
            ))]
        );

        // Zahl: alles markieren, mit Komma neu tippen.
        let mut got = dialog_klick(&ctx, &mut d, spalte(&seen, &labels, "Anzahl", 40.0));
        dialog_bild(&ctx, &mut d, vec![taste(Key::A, Modifiers::COMMAND)]);
        got.extend(dialog_bild(&ctx, &mut d, vec![Event::Text("3,75".into())]).0);
        assert_eq!(
            got,
            vec![DialogEvent::Changed((
                "anzahl".into(),
                FieldValue::Number((3.75, String::new()))
            ))]
        );
        // Ungültig: kein `changed`, der letzte gültige Wert bleibt.
        let (ev, _) = dialog_bild(&ctx, &mut d, vec![Event::Text("x".into())]);
        assert_eq!(ev, None);
        dialog_bild(&ctx, &mut d, vec![taste(Key::Backspace, Modifiers::NONE)]);

        // Haken: anklicken meldet `changed`.
        let got = dialog_klick(&ctx, &mut d, spalte(&seen, &labels, "Laut", 7.0));
        assert_eq!(
            got,
            vec![DialogEvent::Changed((
                "laut".into(),
                FieldValue::Toggle(true)
            ))]
        );

        // OK: alle Werte in der Reihenfolge der Felder.
        let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
        let ok = find(&seen, "OK").unwrap().rect.center();
        let got = dialog_klick(&ctx, &mut d, ok);
        assert_eq!(
            got,
            vec![DialogEvent::Ok(vec![
                ("name".into(), FieldValue::Text("Dennis".into())),
                ("anzahl".into(), FieldValue::Number((3.75, String::new()))),
                ("laut".into(), FieldValue::Toggle(true)),
            ])]
        );
    });
}

#[test]
fn cancel_on_escape() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let mut d = OpenPluginDialog::new("planora.probe", beschreibung());
        let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
        let (ev, _) = dialog_bild(&ctx, &mut d, vec![taste(Key::Escape, Modifiers::NONE)]);
        assert_eq!(ev, Some(DialogEvent::Cancel), "Esc");
        // „Abbrechen“ ebenso.
        let at = find(&seen, "Abbrechen").unwrap().rect.center();
        assert_eq!(dialog_klick(&ctx, &mut d, at), vec![DialogEvent::Cancel]);
    });
}

#[test]
fn reopen_keeps_values() {
    let mut d = OpenPluginDialog::new("planora.probe", beschreibung());
    d.values
        .insert("name".into(), FieldValue::Text("Dennis".into()));
    d.values.insert("laut".into(), FieldValue::Toggle(true));
    let mut neu = beschreibung();
    // „laut“ ist jetzt eine Zahl, „anzahl“ fehlt, „neu“ kommt dazu.
    neu.fields = vec![
        feld("name", "probe-name", FieldKind::Text("leer".into())),
        feld(
            "laut",
            "probe-laut",
            FieldKind::Number(NumberField {
                value: 1.0,
                unit: Unit::Length,
                formula: "1 mm".into(),
            }),
        ),
        feld("neu", "probe-neu", FieldKind::Toggle(true)),
    ];
    d.reopen(neu.clone());
    assert_eq!(d.spec, neu);
    assert_eq!(
        d.all_values(),
        vec![
            ("name".into(), FieldValue::Text("Dennis".into())),
            ("laut".into(), FieldValue::Number((1.0, "1 mm".into()))),
            ("neu".into(), FieldValue::Toggle(true)),
        ]
    );

    // Über die Plug-ins: `open-dialog` mit derselben id ersetzt die Felder und behält den Wert.
    let (mut ws, ctx) = arbeitsbereich("wieder", &["beispiel-hallo"]);
    ws.plugins
        .host
        .run_command("planora.beispiel-hallo", "hallo");
    bild(&mut ws, &ctx, vec![]);
    ws.plugins.dialogs[0]
        .values
        .insert("name".into(), FieldValue::Text("Dennis".into()));
    ws.plugins
        .host
        .run_command("planora.beispiel-hallo", "hallo");
    let seen = bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.dialogs.len(), 1, "ersetzt, nicht doppelt");
    assert!(find(&seen, "Dennis").is_some(), "{}", join(&seen));
}

#[test]
fn language_switch_retranslates() {
    let (mut ws, ctx) = arbeitsbereich("sprache", &["beispiel-hallo"]);
    ws.plugins
        .host
        .run_command("planora.beispiel-hallo", "hallo");
    let seen = bild(&mut ws, &ctx, vec![]);
    assert!(find(&seen, "Hallo").is_some(), "{}", join(&seen));
    assert!(find(&seen, "Laut").is_some(), "{}", join(&seen));
    let seen = planora_i18n::with_lang(&planora_i18n::english(), || bild(&mut ws, &ctx, vec![]));
    assert!(find(&seen, "Hello").is_some(), "{}", join(&seen));
    assert!(find(&seen, "Loud").is_some(), "{}", join(&seen));
    assert!(find(&seen, "Cancel").is_some(), "{}", join(&seen));
    assert!(find(&seen, "Hallo").is_none(), "{}", join(&seen));
}

// ---- Mit den Test-Paketen -------------------------------------------------------------------

/// Fundorte in Temp mit den Paketen `pakete` (Namen der Dateien in den Testdaten des Hosts).
fn orte(name: &str, pakete: &[&str]) -> Places {
    let root = common::temp_root(&format!("planora-plugin-dialog-{name}"));
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    for paket in pakete {
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../planora-plugin-host/tests/data")
            .join(format!("{paket}.pcplugin"));
        let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
        plugin_places::install(&p, &pkg, None).unwrap();
    }
    p
}

/// Arbeitsbereich mit Konfiguration in Temp und gestarteten Plug-ins aus `pakete`.
fn arbeitsbereich(name: &str, pakete: &[&str]) -> (Workspace, egui::Context) {
    let mut ws = Workspace::new(None, Config::default());
    let cfg = common::temp_root(&format!("planora-plugin-dialog-cfg-{name}"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws.plugins = Plugins::new(orte(name, pakete), &ws.config);
    ws.plugins.host.set_language("de");
    let ctx = kontext();
    let start = Instant::now();
    while ws
        .plugins
        .host
        .entries()
        .iter()
        .any(|e| e.state == EntryState::Loading)
    {
        bild(&mut ws, &ctx, vec![]);
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    (ws, ctx)
}

/// Ein Bild mit `events`; zeichnet nur, was `plugins::show` zeichnet. Liefert die Texte.
fn bild(ws: &mut Workspace, ctx: &egui::Context, events: Vec<Event>) -> Vec<Seen> {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        events,
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| plugins::show(ui.ctx(), ws));
    let seen = collect_seen(&out.shapes);
    out.drop_without_applying_deltas();
    seen
}

fn klick_bei(ws: &mut Workspace, ctx: &egui::Context, at: Pos2) -> Vec<Seen> {
    let [a, b, c] = druck(at);
    bild(ws, ctx, a);
    bild(ws, ctx, b);
    bild(ws, ctx, c)
}

/// Beweis vor dem Einfrieren (Task 18): `ui.close-dialog` schließt den offenen Dialog des
/// Plug-ins (`vertrag` Fall 2 öffnet „Vertrag“, Fall 3 schließt ihn); ein zweites Schließen
/// tut nichts.
#[test]
fn close_dialog_closes_plugin_dialog() {
    let (mut ws, ctx) = arbeitsbereich("schliessen", &["test-faelle"]);
    let fall = |ws: &mut Workspace, n: u64| {
        ws.plugins.host.run_command_in(
            FAELLE,
            "vertrag",
            CommandContext {
                workspace: None,
                target: Some(n),
            },
        );
    };
    fall(&mut ws, VERTRAG_DIALOG_AUF);
    let seen = bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.dialogs.len(), 1);
    assert_eq!(ws.plugins.dialogs[0].spec.id, "vertrag");
    assert!(find(&seen, "Vertrag").is_some(), "{}", join(&seen));
    fall(&mut ws, VERTRAG_DIALOG_ZU);
    let seen = bild(&mut ws, &ctx, vec![]);
    assert!(ws.plugins.dialogs.is_empty(), "Dialog zu");
    assert!(find(&seen, "Vertrag").is_none(), "{}", join(&seen));
    fall(&mut ws, VERTRAG_DIALOG_ZU);
    bild(&mut ws, &ctx, vec![]);
    assert!(ws.plugins.dialogs.is_empty());
    assert_eq!(
        ws.plugins
            .host
            .entries()
            .iter()
            .find(|e| e.id == FAELLE)
            .unwrap()
            .state,
        EntryState::Running
    );
}

/// Der Ausfall eines Plug-ins über die Oberfläche: „Abbrechen“ im Dialog meldet `cancel` an das
/// Plug-in, dessen `handle-dialog` endlos läuft; danach ist der Dialog weg und die Fehlerleiste da.
#[test]
fn failure_through_the_dialog_buttons() {
    let (mut ws, ctx) = arbeitsbereich("ausfall-knopf", &["test-faelle"]);
    let edits = ws.active_tab().state.document.edit_count();
    ws.plugins
        .host
        .run_command("planora.test-faelle", "langsam-dialog");
    let seen = bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.dialogs.len(), 1);
    assert!(find(&seen, "Langsam").is_some(), "{}", join(&seen));
    let cancel = find(&seen, "Abbrechen")
        .unwrap_or_else(|| panic!("Abbrechen fehlt: {}", join(&seen)))
        .rect
        .center();
    let mut seen = klick_bei(&mut ws, &ctx, cancel);
    let failed = "Das Plug-in Test-Fälle wurde wegen eines Fehlers angehalten.";
    for _ in 0..5 {
        if find(&seen, failed).is_some() {
            break;
        }
        seen = bild(&mut ws, &ctx, vec![]);
    }
    assert!(ws.plugins.dialogs.is_empty(), "Dialog weg");
    assert!(find(&seen, "Langsam").is_none(), "{}", join(&seen));
    assert!(
        find(&seen, failed).is_some(),
        "Fehlerleiste: {}",
        join(&seen)
    );
    assert_eq!(ws.active_tab().state.document.edit_count(), edits);
}

#[test]
fn hallo_end_to_end() {
    let (mut ws, ctx) = arbeitsbereich("hallo", &["beispiel-hallo"]);
    ws.plugins
        .host
        .run_command("planora.beispiel-hallo", "hallo");
    let seen = bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.dialogs.len(), 1);
    assert_eq!(ws.plugins.dialogs[0].plugin, HALLO);
    assert_eq!(ws.plugins.dialogs[0].spec.id, "gruss");
    for t in ["Hallo", "Name", "Laut", "OK", "Abbrechen"] {
        assert!(find(&seen, t).is_some(), "„{t}“ fehlt: {}", join(&seen));
    }
    // Name eintippen, OK.
    klick_bei(
        &mut ws,
        &ctx,
        spalte(&seen, &["Name", "Laut"], "Name", 40.0),
    );
    bild(&mut ws, &ctx, vec![Event::Text("Dennis".into())]);
    let ok = find(&seen, "OK").unwrap().rect.center();
    klick_bei(&mut ws, &ctx, ok);
    assert!(ws.plugins.dialogs.is_empty(), "nach OK zu");
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(
        ws.active_tab().state.message.as_deref(),
        Some("Beispiel-Hallo: Hallo, Dennis!")
    );
}

// ---- Dialogbausteine (Plug-ins Etappe 2, Task 7) --------------------------------------------

fn zahl(value: f64, unit: Unit) -> FieldKind {
    FieldKind::Number(NumberField {
        value,
        unit,
        formula: String::new(),
    })
}

fn dialog_mit(fields: Vec<Field>) -> OpenPluginDialog {
    OpenPluginDialog::new(
        "planora.probe",
        Dialog {
            id: "bausteine".into(),
            title_key: "probe-titel".into(),
            fields,
        },
    )
}

/// Klick an `at` (drei Bilder) mit `env`; gesammelt werden alle Ereignisse des Dialogs.
fn klick_mit(
    ctx: &egui::Context,
    d: &mut OpenPluginDialog,
    at: Pos2,
    env: &DialogEnv<'_>,
) -> Vec<DialogEvent> {
    druck(at)
        .into_iter()
        .filter_map(|e| bild_mit(ctx, d, e, env).0)
        .collect()
}

/// Mitte des Texts `text` (muss zu sehen sein).
fn mitte(seen: &[Seen], text: &str) -> Pos2 {
    find(seen, text)
        .unwrap_or_else(|| panic!("„{text}“ fehlt: {}", join(seen)))
        .rect
        .center()
}

#[test]
fn number_with_unit_and_formula() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        with_unit(DisplayUnit::Millimeter, || {
            let ctx = kontext();
            let mut doc = Document::new();
            doc.add_parameter("Breite", "40", ParamUnit::Length, "")
                .unwrap();
            let scope = doc.param_scope();
            let env = DialogEnv {
                scope: &scope,
                model_read: false,
                sketch_open: false,
                package_dir: None,
            };
            let mut d = dialog_mit(vec![feld(
                "breite",
                "probe-breite",
                zahl(10.0, Unit::Length),
            )]);
            let (_, seen) = bild_mit(&ctx, &mut d, vec![], &env);
            for t in ["Breite", "10", "mm"] {
                assert!(find(&seen, t).is_some(), "„{t}“ fehlt: {}", join(&seen));
            }
            let at = spalte(&seen, &["Breite"], "Breite", 30.0);
            let mut got = klick_mit(&ctx, &mut d, at, &env);
            bild_mit(&ctx, &mut d, vec![taste(Key::A, Modifiers::COMMAND)], &env);
            got.extend(bild_mit(&ctx, &mut d, vec![Event::Text("Breite/2".into())], &env).0);
            assert_eq!(
                got,
                vec![DialogEvent::Changed((
                    "breite".into(),
                    FieldValue::Number((20.0, "Breite/2".into()))
                ))]
            );
            let (_, seen) = bild_mit(&ctx, &mut d, vec![], &env);
            assert!(find(&seen, "= 20,00 mm").is_some(), "{}", join(&seen));

            // Ein Formelfehler: kein Ereignis, die Meldung steht da, „OK“ ist gesperrt.
            let (ev, _) = bild_mit(&ctx, &mut d, vec![Event::Text("/".into())], &env);
            assert_eq!(ev, None);
            let (_, seen) = bild_mit(&ctx, &mut d, vec![], &env);
            assert!(find(&seen, "= 20,00 mm").is_none(), "{}", join(&seen));
            assert!(d.has_invalid_number(&scope));
            let ok = mitte(&seen, "OK");
            assert_eq!(klick_mit(&ctx, &mut d, ok, &env), vec![], "OK gesperrt");
            // Wieder gültig, dann OK: Wert in mm und der Formeltext.
            let at = spalte(&seen, &["Breite"], "Breite", 60.0);
            klick_mit(&ctx, &mut d, at, &env);
            bild_mit(&ctx, &mut d, vec![taste(Key::End, Modifiers::NONE)], &env);
            bild_mit(
                &ctx,
                &mut d,
                vec![taste(Key::Backspace, Modifiers::NONE)],
                &env,
            );
            let (_, seen) = bild_mit(&ctx, &mut d, vec![], &env);
            assert!(!d.has_invalid_number(&scope));
            let got = klick_mit(&ctx, &mut d, mitte(&seen, "OK"), &env);
            assert_eq!(
                got,
                vec![DialogEvent::Ok(vec![(
                    "breite".into(),
                    FieldValue::Number((20.0, "Breite/2".into()))
                )])]
            );
        })
    });
}

#[test]
fn inch_display() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        with_unit(DisplayUnit::Zoll, || {
            let ctx = kontext();
            let mut d = dialog_mit(vec![
                feld("laenge", "probe-breite", zahl(50.8, Unit::Length)),
                feld("winkel", "probe-winkel", zahl(45.0, Unit::Angle)),
            ]);
            let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
            for t in ["2", "in", "45", "°"] {
                assert!(find(&seen, t).is_some(), "„{t}“ fehlt: {}", join(&seen));
            }
            let labels = ["Breite", "Winkel"];
            let mut got = dialog_klick(&ctx, &mut d, spalte(&seen, &labels, "Breite", 30.0));
            dialog_bild(&ctx, &mut d, vec![taste(Key::A, Modifiers::COMMAND)]);
            got.extend(dialog_bild(&ctx, &mut d, vec![Event::Text("3".into())]).0);
            let [DialogEvent::Changed((id, FieldValue::Number((v, f))))] = got.as_slice() else {
                panic!("{got:?}");
            };
            assert_eq!(id, "laenge");
            assert!((v - 76.2).abs() < 1e-9, "{v}");
            assert_eq!(f, "", "reine Zahl ohne Formeltext");
            // Winkel bleiben in Grad.
            let mut got = dialog_klick(&ctx, &mut d, spalte(&seen, &labels, "Winkel", 30.0));
            dialog_bild(&ctx, &mut d, vec![taste(Key::A, Modifiers::COMMAND)]);
            got.extend(dialog_bild(&ctx, &mut d, vec![Event::Text("30".into())]).0);
            assert_eq!(
                got,
                vec![DialogEvent::Changed((
                    "winkel".into(),
                    FieldValue::Number((30.0, String::new()))
                ))]
            );
        })
    });
}

fn optionen(ids: &[(&str, &str)]) -> Vec<OptionItem> {
    ids.iter()
        .map(|(id, key)| OptionItem {
            id: (*id).into(),
            label_key: (*key).into(),
        })
        .collect()
}

/// Tabelle mit zwei Spalten und `n` Zeilen „Zeile i“ (Kennung „ri“).
fn tabelle(n: usize) -> FieldKind {
    let columns = vec![
        Column {
            id: "name".into(),
            label_key: "sp-name".into(),
        },
        Column {
            id: "wert".into(),
            label_key: "sp-wert".into(),
        },
    ];
    let rows = (0..n)
        .map(|i| Row {
            id: format!("r{i}"),
            cells: vec![format!("Zeile {i}"), format!("{}", i * 10)],
        })
        .collect();
    FieldKind::Table((columns, rows, None))
}

#[test]
fn choice_buttons_table_events() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let mut d = dialog_mit(vec![
            feld(
                "wahl",
                "probe-wahl",
                FieldKind::Choice((optionen(&[("a", "opt-a"), ("b", "opt-b")]), "a".into())),
            ),
            feld(
                "knopf",
                "probe-knopf",
                FieldKind::Buttons((optionen(&[("x", "k-x"), ("y", "k-y")]), "x".into())),
            ),
            feld("trenner", "", FieldKind::Separator),
            feld("tabelle", "probe-tabelle", tabelle(15)),
        ]);
        dialog_bild(&ctx, &mut d, vec![]);
        let (ev, seen) = dialog_bild(&ctx, &mut d, vec![]);
        assert_eq!(ev, None);
        for t in [
            "Wahl",
            "Erste",
            "Seite",
            "Links",
            "Rechts",
            "Teile",
            "Bezeichnung",
            "Wert",
            "Zeile 0",
            "Zeile 11",
        ] {
            assert!(find(&seen, t).is_some(), "„{t}“ fehlt: {}", join(&seen));
        }
        // Mehr als 12 Zeilen: Der Rest steht erst nach dem Rollen da.
        assert!(find(&seen, "Zeile 14").is_none(), "{}", join(&seen));

        // Ausklappliste: öffnen, „Zweite“ wählen.
        let got = dialog_klick(&ctx, &mut d, mitte(&seen, "Erste"));
        assert_eq!(got, vec![]);
        let (_, offen) = dialog_bild(&ctx, &mut d, vec![]);
        let got = dialog_klick(&ctx, &mut d, mitte(&offen, "Zweite"));
        assert_eq!(
            got,
            vec![DialogEvent::Changed((
                "wahl".into(),
                FieldValue::Choice("b".into())
            ))]
        );
        // Knopfgruppe.
        let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
        let got = dialog_klick(&ctx, &mut d, mitte(&seen, "Rechts"));
        assert_eq!(
            got,
            vec![DialogEvent::Changed((
                "knopf".into(),
                FieldValue::Choice("y".into())
            ))]
        );
        // Tabelle: eine Zeile anklicken wählt sie (nur eine).
        let got = dialog_klick(&ctx, &mut d, mitte(&seen, "Zeile 3"));
        assert_eq!(
            got,
            vec![DialogEvent::Changed((
                "tabelle".into(),
                FieldValue::Table(Some("r3".into()))
            ))]
        );
        let got = dialog_klick(&ctx, &mut d, mitte(&seen, "50"));
        assert_eq!(
            got,
            vec![DialogEvent::Changed((
                "tabelle".into(),
                FieldValue::Table(Some("r5".into()))
            ))]
        );
        // Rollen in der Tabelle.
        let rad = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -400.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Unknown,
        };
        let ueber = mitte(&seen, "Zeile 6");
        dialog_bild(&ctx, &mut d, vec![Event::PointerMoved(ueber)]);
        for _ in 0..3 {
            dialog_bild(&ctx, &mut d, vec![rad.clone()]);
        }
        let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
        assert!(find(&seen, "Zeile 14").is_some(), "{}", join(&seen));
        assert!(find(&seen, "Bezeichnung").is_some(), "Kopf rollt nicht mit");

        // OK: alle Werte (der Trenner hat keinen).
        let got = dialog_klick(&ctx, &mut d, mitte(&seen, "OK"));
        assert_eq!(
            got,
            vec![DialogEvent::Ok(vec![
                ("wahl".into(), FieldValue::Choice("b".into())),
                ("knopf".into(), FieldValue::Choice("y".into())),
                ("tabelle".into(), FieldValue::Table(Some("r5".into()))),
            ])]
        );
    });
    // Spaltenköpfe in der Sprache des Programms.
    planora_i18n::with_lang(&planora_i18n::english(), || {
        let ctx = kontext();
        let mut d = dialog_mit(vec![feld("tabelle", "probe-tabelle", tabelle(2))]);
        let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
        assert!(find(&seen, "Designation").is_some(), "{}", join(&seen));
    });
}

#[test]
fn group_collapsible() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let mut d = dialog_mit(vec![
            feld("laut", "probe-laut", FieldKind::Toggle(false)),
            feld(
                "mehr",
                "",
                FieldKind::Group(("probe-gruppe".into(), true, vec!["name".into()])),
            ),
            feld("name", "probe-name", FieldKind::Text("Dennis".into())),
        ]);
        let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
        assert!(find(&seen, "Mehr Optionen").is_some(), "{}", join(&seen));
        assert!(find(&seen, "Laut").is_some(), "{}", join(&seen));
        // Eingeklappt: das Feld der Gruppe ist nicht zu sehen (auch nicht an seinem Platz).
        assert!(find(&seen, "Name").is_none(), "{}", join(&seen));
        assert!(find(&seen, "Dennis").is_none(), "{}", join(&seen));
        // Aufklappen: kein Ereignis an das Plug-in.
        let got = dialog_klick(&ctx, &mut d, mitte(&seen, "Mehr Optionen"));
        assert_eq!(got, vec![]);
        let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
        let (_, seen) = if find(&seen, "Dennis").is_some() {
            (None, seen)
        } else {
            dialog_bild(&ctx, &mut d, vec![])
        };
        assert!(find(&seen, "Name").is_some(), "{}", join(&seen));
        assert!(find(&seen, "Dennis").is_some(), "{}", join(&seen));
        let name = find(&seen, "Name").unwrap().rect;
        let titel = find(&seen, "Mehr Optionen").unwrap().rect;
        assert!(name.min.y > titel.max.y, "unter dem Titel");
        // Die Felder der Gruppe zählen bei „OK“ mit, in der Reihenfolge der Felder.
        let got = dialog_klick(&ctx, &mut d, mitte(&seen, "OK"));
        assert_eq!(
            got,
            vec![DialogEvent::Ok(vec![
                ("laut".into(), FieldValue::Toggle(false)),
                ("name".into(), FieldValue::Text("Dennis".into())),
            ])]
        );
    });
}

fn skizzen_feld() -> OpenPluginDialog {
    dialog_mit(vec![feld(
        "skizze",
        "probe-skizze",
        FieldKind::Pick(PickKind::Sketch),
    )])
}

#[test]
fn pick_without_right_disabled() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let mut d = skizzen_feld();
        // Im ersten Bild misst egui das neue Fenster nur aus; Klicks gehen ab dem zweiten.
        dialog_bild(&ctx, &mut d, vec![]);
        let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
        let hinweis = planora_i18n::tr!("plugin-pick-needs-right");
        assert!(find(&seen, &hinweis).is_some(), "{}", join(&seen));
        let knopf = planora_i18n::tr!("plugin-pick-select");
        let got = dialog_klick(&ctx, &mut d, mitte(&seen, &knopf));
        assert_eq!(got, vec![]);
        assert_eq!(d.picking, None, "kein Wahlmodus ohne Recht");
        assert_eq!(d.pick_kind(), None);
        // Ohne Wahl: `none` bei „OK“.
        let got = dialog_klick(&ctx, &mut d, mitte(&seen, "OK"));
        assert_eq!(
            got,
            vec![DialogEvent::Ok(vec![(
                "skizze".into(),
                FieldValue::Picked(Picked::None)
            )])]
        );
    });
}

/// Skizze auf XY mit zwei Rechtecken (Profil 0 und 1), beendet; Kamera von oben.
fn skizze_mit_rechtecken() -> (AppState, FeatureId) {
    let mut s = AppState::new();
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    let sk = s.session_sketch_mut().unwrap().1;
    sk.add_rectangle(DVec2::new(-60.0, 0.0), DVec2::new(-50.0, 10.0))
        .unwrap();
    sk.add_rectangle(DVec2::new(-40.0, 0.0), DVec2::new(-30.0, 10.0))
        .unwrap();
    s.close_sketch();
    s.camera_mut().set_view(ViewFace::Top);
    s.camera_mut().target = glam::Vec3::new(-45.0, 5.0, 0.0);
    s.camera_mut().distance = 160.0;
    (s, id)
}

fn ansicht_bild(ctx: &egui::Context, s: &mut AppState, events: Vec<Event>) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        events,
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| viewport::show_in(ui, s, None));
    out.drop_without_applying_deltas();
}

fn ansicht_klick(ctx: &egui::Context, s: &mut AppState, at: Pos2) {
    for e in druck(at) {
        ansicht_bild(ctx, s, e);
    }
    ansicht_bild(ctx, s, vec![]);
}

fn bildpunkt(s: &AppState, id: FeatureId, p: DVec2) -> Pos2 {
    let frame = *s.document.sketch_of(id).unwrap().frame();
    let v = planora_app::sketch_view::sketch_to_screen(
        s.camera(),
        &frame,
        glam::Vec2::new(1920.0, 1080.0),
        p,
    )
    .unwrap();
    Pos2::new(v.x, v.y)
}

#[test]
fn pick_sketch_returns_id() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let scope = ParamScope::default();
        let env = DialogEnv {
            scope: &scope,
            model_read: true,
            sketch_open: false,
            package_dir: None,
        };
        let mut d = skizzen_feld();
        bild_mit(&ctx, &mut d, vec![], &env);
        let (_, seen) = bild_mit(&ctx, &mut d, vec![], &env);
        let knopf = planora_i18n::tr!("plugin-pick-select");
        let hinweis = planora_i18n::tr!("plugin-pick-needs-right");
        assert!(find(&seen, &hinweis).is_none(), "{}", join(&seen));
        // Klick startet den Wahlmodus (noch kein Ereignis).
        let got = klick_mit(&ctx, &mut d, mitte(&seen, &knopf), &env);
        assert_eq!(got, vec![]);
        assert_eq!(d.picking.as_deref(), Some("skizze"));
        assert_eq!(d.pick_kind(), Some(PickKind::Sketch));
        let (_, seen) = bild_mit(&ctx, &mut d, vec![], &env);
        let bitte = planora_i18n::tr!("plugin-pick-sketch-hint");
        assert!(find(&seen, &bitte).is_some(), "{}", join(&seen));

        // In der 3D-Ansicht: Klick auf eine Kurve der Skizze liefert die Skizze.
        let (mut s, id) = skizze_mit_rechtecken();
        s.model_pick = Some(ModelPick::new(ModelPickKind::Sketch));
        let ansicht = kontext();
        ansicht_bild(&ansicht, &mut s, vec![]);
        let kante = bildpunkt(&s, id, DVec2::new(-60.0, 5.0));
        ansicht_klick(&ansicht, &mut s, kante);
        let done = s.model_pick.as_ref().and_then(|p| p.done.clone());
        assert_eq!(done, Some(ModelPicked::Sketch(id)));

        // Zurück an den Dialog: `changed` mit der Kennung der Skizze, der Wahlmodus ist aus.
        let ev = d.finish_pick(Picked::Sketch(id.0));
        assert_eq!(
            ev,
            Some(DialogEvent::Changed((
                "skizze".into(),
                FieldValue::Picked(Picked::Sketch(id.0))
            )))
        );
        assert_eq!(d.picking, None);
        let (_, seen) = bild_mit(&ctx, &mut d, vec![], &env);
        let eins = planora_i18n::tr!("plugin-pick-one");
        assert!(find(&seen, &eins).is_some(), "{}", join(&seen));

        // Abbruch mit Esc: kein Ereignis, der Wert bleibt, der Dialog bleibt offen.
        klick_mit(&ctx, &mut d, mitte(&seen, &eins), &env);
        assert!(d.picking.is_some());
        let (ev, _) = bild_mit(
            &ctx,
            &mut d,
            vec![taste(Key::Escape, Modifiers::NONE)],
            &env,
        );
        assert_eq!(ev, None, "Esc bricht nur das Wählen ab");
        assert_eq!(d.picking, None);
        assert_eq!(d.finish_pick(Picked::Sketch(99)), None, "nichts mehr offen");
        let (_, seen) = bild_mit(&ctx, &mut d, vec![], &env);
        let got = klick_mit(&ctx, &mut d, mitte(&seen, "OK"), &env);
        assert_eq!(
            got,
            vec![DialogEvent::Ok(vec![(
                "skizze".into(),
                FieldValue::Picked(Picked::Sketch(id.0))
            )])]
        );

        // Esc in der Ansicht bricht ebenso ab.
        let mut s2 = skizze_mit_rechtecken().0;
        s2.model_pick = Some(ModelPick::new(ModelPickKind::Sketch));
        ansicht_bild(&ansicht, &mut s2, vec![taste(Key::Escape, Modifiers::NONE)]);
        assert_eq!(
            s2.model_pick.as_ref().and_then(|p| p.done.clone()),
            Some(ModelPicked::Cancelled)
        );
    });
}

#[test]
fn profil_waehlen_liefert_key() {
    let ctx = kontext();
    let (mut s, id) = skizze_mit_rechtecken();
    s.model_pick = Some(ModelPick::new(ModelPickKind::Profile));
    ansicht_bild(&ctx, &mut s, vec![]);
    // Überfahren hebt das Profil hervor, ein Klick daneben wählt nichts.
    let b = bildpunkt(&s, id, DVec2::new(-35.0, 5.0));
    ansicht_bild(&ctx, &mut s, vec![Event::PointerMoved(b)]);
    assert_eq!(
        s.model_pick
            .as_ref()
            .and_then(|p| p.hover.as_ref().map(|h| (h.sketch, h.index))),
        Some((id, 1))
    );
    let col = theme::sketch_colors(s.dark);
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0));
    let strokes = planora_app::testing::finished_strokes(&s, screen);
    assert!(
        planora_app::testing::fill_triangles(&strokes, col.profile_fill_hover) > 0,
        "überfahrenes Profil gefüllt"
    );
    let daneben = bildpunkt(&s, id, DVec2::new(-45.0, 5.0));
    ansicht_klick(&ctx, &mut s, daneben);
    assert_eq!(s.model_pick.as_ref().and_then(|p| p.done.clone()), None);
    ansicht_klick(&ctx, &mut s, b);
    let key = planora_sketch::profile_key(&s.document.sketch_of(id).unwrap().profiles().refs[1]);
    assert_eq!(
        s.model_pick.as_ref().and_then(|p| p.done.clone()),
        Some(ModelPicked::Profile(id, 1, key.clone()))
    );
    // Die Kennung ist die stabile Kennung des Profils, wie sie `model.profiles` liefert.
    assert!(!key.is_empty());
}

/// Dialog mit einem Körper-Feld.
fn koerper_feld() -> OpenPluginDialog {
    dialog_mit(vec![feld(
        "koerper",
        "probe-koerper",
        FieldKind::Pick(PickKind::Body),
    )])
}

/// Ein 100-mm-Quader um den Ursprung, danach um 10 mm in X verschoben (der Körper stammt jetzt
/// aus dem Verschieben, sein Ersteller ist der Quader); Kamera von oben auf den Quader.
fn verschobener_quader() -> (AppState, FeatureId) {
    let mut s = AppState::new();
    let quader = s
        .create_box(planora_math::DVec3::new(100.0, 100.0, 100.0))
        .unwrap();
    s.move_body(0, planora_math::DVec3::new(10.0, 0.0, 0.0))
        .unwrap();
    s.camera_mut().set_view(ViewFace::Top);
    s.camera_mut().target = glam::Vec3::new(60.0, 50.0, 100.0);
    s.camera_mut().distance = 400.0;
    (s, quader)
}

#[test]
fn koerper_waehlen_liefert_ersteller() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let scope = ParamScope::default();
        let env = DialogEnv {
            scope: &scope,
            model_read: true,
            sketch_open: false,
            package_dir: None,
        };
        let mut d = koerper_feld();
        bild_mit(&ctx, &mut d, vec![], &env);
        let (_, seen) = bild_mit(&ctx, &mut d, vec![], &env);
        let knopf = planora_i18n::tr!("plugin-pick-select");
        klick_mit(&ctx, &mut d, mitte(&seen, &knopf), &env);
        assert_eq!(d.pick_kind(), Some(PickKind::Body));
        let (_, seen) = bild_mit(&ctx, &mut d, vec![], &env);
        let bitte = planora_i18n::tr!("plugin-pick-body-hint");
        assert!(find(&seen, &bitte).is_some(), "{}", join(&seen));

        // In der 3D-Ansicht: Überfahren hebt den Körper hervor, Klick liefert den Ersteller.
        let (mut s, quader) = verschobener_quader();
        assert_ne!(
            s.document.body_creator(s.bodies[0].source),
            s.bodies[0].source.feature,
            "der Körper stammt aus dem Verschieben"
        );
        s.model_pick = Some(ModelPick::new(ModelPickKind::Body));
        let ansicht = kontext();
        let mitte_bild = Pos2::new(960.0, 540.0);
        ansicht_bild(&ansicht, &mut s, vec![Event::PointerMoved(mitte_bild)]);
        ansicht_bild(&ansicht, &mut s, vec![Event::PointerMoved(mitte_bild)]);
        assert_eq!(
            s.model_pick.as_ref().and_then(|p| p.body_hover),
            Some(quader),
            "Körper unter dem Zeiger hervorgehoben"
        );
        assert!(!s.plugin_marks().is_empty(), "Flächen des Körpers leuchten");
        // Ein Klick ins Leere wählt nichts.
        ansicht_klick(&ansicht, &mut s, Pos2::new(20.0, 20.0));
        assert_eq!(s.model_pick.as_ref().and_then(|p| p.done.clone()), None);
        ansicht_klick(&ansicht, &mut s, mitte_bild);
        let done = s.model_pick.as_ref().and_then(|p| p.done.clone());
        assert_eq!(done, Some(ModelPicked::Body(quader)));

        // Zurück an den Dialog: `changed` mit der Kennung des Quaders.
        let ev = d.finish_pick(Picked::Body(quader.0));
        assert_eq!(
            ev,
            Some(DialogEvent::Changed((
                "koerper".into(),
                FieldValue::Picked(Picked::Body(quader.0))
            )))
        );
        assert_eq!(d.picking, None);
    });
}

#[test]
fn esc_beendet_koerperwahl_ohne_wert() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let (mut s, _) = verschobener_quader();
        s.model_pick = Some(ModelPick::new(ModelPickKind::Body));
        let ansicht = kontext();
        ansicht_bild(&ansicht, &mut s, vec![taste(Key::Escape, Modifiers::NONE)]);
        assert_eq!(
            s.model_pick.as_ref().and_then(|p| p.done.clone()),
            Some(ModelPicked::Cancelled)
        );
        // Durch die Arbeitsfläche: der Dialog behält den Wert und beendet nur das Wählen.
        let mut d = koerper_feld();
        d.picking = Some("koerper".into());
        assert_eq!(d.finish_pick(Picked::Sketch(1)), None, "falsche Art");
        d.picking = Some("koerper".into());
        d.cancel_pick();
        assert_eq!(d.picking, None);
        assert_eq!(
            d.values.get("koerper"),
            Some(&FieldValue::Picked(Picked::None)),
            "kein Wert gesetzt"
        );
    });
}

/// Über die Plug-ins: Der Wahlmodus eines Dialogs landet im aktiven Tab, sein Ergebnis im
/// Dialog; ein Abbruch ändert nichts.
#[test]
fn pick_runs_through_the_workspace() {
    let (mut ws, ctx) = arbeitsbereich("wahl", &["test-faelle"]);
    let mut d = skizzen_feld();
    // Ein Dialog eines laufenden Plug-ins (sonst räumt `update` ihn weg).
    d.plugin = FAELLE.into();
    d.picking = Some("skizze".into());
    ws.plugins.dialogs.push(d);
    bild(&mut ws, &ctx, vec![]);
    // Ohne `model-read` (Test-Fälle hat es nicht) bricht der Dialog das Wählen ab.
    assert_eq!(
        ws.active_tab().state.model_pick,
        None,
        "ohne Recht kein Wahlmodus"
    );
    assert_eq!(ws.plugins.dialogs[0].picking, None);

    // Ein Ergebnis aus der Ansicht für einen wählenden Dialog.
    ws.plugins.dialogs[0].picking = Some("skizze".into());
    let mut pick = ModelPick::new(ModelPickKind::Sketch);
    pick.done = Some(ModelPicked::Sketch(FeatureId(7)));
    ws.active_tab_mut().state.model_pick = Some(pick);
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(
        ws.plugins.dialogs[0].values.get("skizze"),
        Some(&FieldValue::Picked(Picked::Sketch(7)))
    );
    assert_eq!(ws.active_tab().state.model_pick, None);

    // Abbruch: der Wert bleibt.
    ws.plugins.dialogs[0].picking = Some("skizze".into());
    let mut pick = ModelPick::new(ModelPickKind::Sketch);
    pick.done = Some(ModelPicked::Cancelled);
    ws.active_tab_mut().state.model_pick = Some(pick);
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.dialogs[0].picking, None);
    assert_eq!(
        ws.plugins.dialogs[0].values.get("skizze"),
        Some(&FieldValue::Picked(Picked::Sketch(7)))
    );
    assert_eq!(ws.active_tab().state.model_pick, None);

    // Ein Körper und ein Profil kommen mit Kennung und Schlüssel im Dialog an.
    ws.plugins.dialogs[0] = koerper_feld();
    ws.plugins.dialogs[0].plugin = FAELLE.into();
    ws.plugins.dialogs[0].picking = Some("koerper".into());
    let mut pick = ModelPick::new(ModelPickKind::Body);
    pick.done = Some(ModelPicked::Body(FeatureId(5)));
    ws.active_tab_mut().state.model_pick = Some(pick);
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(
        ws.plugins.dialogs[0].values.get("koerper"),
        Some(&FieldValue::Picked(Picked::Body(5)))
    );
}

/// Bilder, bis in der Statuszeile eine Meldung mit `teil` steht (höchstens 50).
fn warte_auf_meldung(ws: &mut Workspace, ctx: &egui::Context, teil: &str) -> String {
    for _ in 0..50 {
        bild(ws, ctx, vec![]);
        if let Some(m) = ws.active_tab().state.message.clone()
            && m.contains(teil)
        {
            return m;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!(
        "keine Meldung mit „{teil}“: {:?}",
        ws.active_tab().state.message
    );
}

/// Alle Bausteine über ein echtes Plug-in (Test-Fälle, `bausteine`): gezeichnet, und die
/// Ereignisse kommen mit ihren Werten beim Plug-in an (es meldet sie zurück).
#[test]
fn all_kinds_end_to_end() {
    let (mut ws, ctx) = arbeitsbereich("bausteine", &["test-faelle"]);
    ws.plugins.host.run_command(FAELLE, "bausteine");
    bild(&mut ws, &ctx, vec![]);
    let seen = bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.dialogs.len(), 1);
    for t in [
        "Bausteine",
        "Alle Feldarten",
        "Länge",
        "mm",
        "Winkel",
        "°",
        "Anzahl",
        "Erste Art",
        "Links",
        "Rechts",
        "Teile",
        "Bezeichnung",
        "Teil 0",
        "Teil 11",
        "Im Modell",
    ] {
        assert!(find(&seen, t).is_some(), "„{t}“ fehlt: {}", join(&seen));
    }
    assert!(find(&seen, "Teil 19").is_none(), "rollt: {}", join(&seen));
    assert!(
        find(&seen, "Skizze").is_none(),
        "Gruppe zu: {}",
        join(&seen)
    );

    klick_bei(&mut ws, &ctx, mitte(&seen, "Rechts"));
    let m = warte_auf_meldung(&mut ws, &ctx, "changed");
    assert!(m.ends_with("changed seite: choice r"), "{m}");
    klick_bei(&mut ws, &ctx, mitte(&seen, "Teil 2"));
    let m = warte_auf_meldung(&mut ws, &ctx, "teile");
    assert!(m.ends_with("changed teile: table r2"), "{m}");

    // Gruppe auf: die Wahlfelder, ohne `model-read` gesperrt.
    klick_bei(&mut ws, &ctx, mitte(&seen, "Im Modell"));
    let seen = bild(&mut ws, &ctx, vec![]);
    assert!(find(&seen, "Skizze").is_some(), "{}", join(&seen));
    assert!(find(&seen, "Profil").is_some(), "{}", join(&seen));
    let hinweis = planora_i18n::tr!("plugin-pick-needs-right");
    assert!(find(&seen, &hinweis).is_some(), "{}", join(&seen));

    klick_bei(&mut ws, &ctx, mitte(&seen, "OK"));
    assert!(ws.plugins.dialogs.is_empty(), "nach OK zu");
    let m = warte_auf_meldung(&mut ws, &ctx, "ok ");
    for teil in [
        "name: text ",
        "laenge: number 10 \"\"",
        "winkel: number 45 \"\"",
        "anzahl: number 3 \"\"",
        "an: toggle true",
        "art: choice a",
        "seite: choice r",
        "teile: table r2",
        "skizze: picked none",
        "profil: picked none",
    ] {
        assert!(m.contains(teil), "„{teil}“ fehlt: {m}");
    }
}

// ---- Fix-Runde 1 (Task 7) -------------------------------------------------------------------

/// Dienste, die nur `model-read` anbieten (Dokument und Dateien gibt es nicht).
struct NurModell;

impl planora_plugin_host::HostServices for NurModell {
    fn offers(&self, right: planora_plugin_host::manifest::Right) -> bool {
        right == planora_plugin_host::manifest::Right::ModelRead
    }
    fn document_get(&mut self, _: &str) -> Option<planora_plugin_host::runtime::Section> {
        None
    }
    fn document_begin(&mut self, _: &str, _: &str, _: &str, _: bool) -> Result<(), String> {
        Err("kein Dokument".into())
    }
    fn document_set(
        &mut self,
        _: &str,
        _: planora_plugin_host::runtime::Section,
    ) -> Result<(), String> {
        Err("kein Dokument".into())
    }
    fn document_remove(&mut self, _: &str) -> Result<(), String> {
        Err("kein Dokument".into())
    }
    fn document_commit(&mut self, _: &str) -> Result<(), String> {
        Err("kein Dokument".into())
    }
    fn document_rollback(&mut self, _: &str) {}
    fn files_read(&mut self, _: &str, _: u64) -> Result<Vec<u8>, String> {
        Err("keine Datei".into())
    }
    fn files_write(&mut self, _: &str, _: u64, _: &[u8]) -> Result<(), String> {
        Err("keine Datei".into())
    }
}

/// Arbeitsbereich mit Test-Fälle, dem `model-read` erteilt ist (Manifest, gespeicherte Antwort,
/// Dienste, die es anbieten); darin ein Dialog mit einem Skizzen-Wahlfeld (wählt noch nicht).
fn modellrecht_arbeitsbereich(name: &str) -> (Workspace, egui::Context) {
    let p = orte(name, &["test-faelle"]);
    let toml = p.user.join(FAELLE).join("plugin.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(
        &toml,
        text.replace("rights = [\"net\"]", "rights = [\"net\", \"model-read\"]"),
    )
    .unwrap();
    let mut config = Config::default();
    config.plugins.insert(
        FAELLE.to_string(),
        planora_project::config::PluginConfig {
            enabled: true,
            rights: std::collections::BTreeMap::from([(
                "model-read".to_string(),
                "allowed".to_string(),
            )]),
            author: Some("Dennis Guse".to_string()),
            net_hosts: Vec::new(),
            source: Some("file".to_string()),
            folder: None,
            folder_write: false,
            settings: Default::default(),
        },
    );
    let mut ws = Workspace::new(None, config.clone());
    let cfg = common::temp_root(&format!("planora-plugin-dialog-cfg-{name}"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws.plugins = Plugins::new(p, &config);
    ws.plugins.host.set_services(Box::new(NurModell));
    ws.plugins.host.set_language("de");
    let ctx = kontext();
    let start = Instant::now();
    while ws
        .plugins
        .host
        .entries()
        .iter()
        .any(|e| e.state == EntryState::Loading)
    {
        bild(&mut ws, &ctx, vec![]);
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        ws.plugins
            .host
            .granted(FAELLE, planora_plugin_host::manifest::Right::ModelRead),
        "model-read erteilt"
    );
    let mut d = skizzen_feld();
    d.plugin = FAELLE.into();
    ws.plugins.dialogs.push(d);
    bild(&mut ws, &ctx, vec![]);
    (ws, ctx)
}

/// Wie [`modellrecht_arbeitsbereich`], der Dialog wählt schon.
fn waehlender_arbeitsbereich(name: &str) -> (Workspace, egui::Context) {
    let (mut ws, ctx) = modellrecht_arbeitsbereich(name);
    ws.plugins.dialogs[0].picking = Some("skizze".into());
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.dialogs[0].picking.as_deref(), Some("skizze"));
    assert!(
        ws.active_tab().state.model_pick.is_some(),
        "Wahlmodus läuft"
    );
    (ws, ctx)
}

/// Beginnt „Im Modell wählen“, enden die übrigen Wahlmodi des Tabs wie mit Esc.
#[test]
fn plugin_pick_start_ends_other_picks() {
    let (mut ws, ctx) = modellrecht_arbeitsbereich("neuester-modus");
    // „Skizze extrudieren“ mit Profilwahl läuft.
    let tab = ws.active_tab_mut();
    let s = &mut tab.state;
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 10.0))
        .unwrap();
    s.close_sketch();
    tab.dialog = Some(planora_app::create_dialog::CreateDialog::extrude_sketch(
        &tab.state, id,
    ));
    tab.state.profile_pick = Some(planora_app::state::ProfilePick {
        sketch: id,
        selected: vec![0],
        hover: Vec::new(),
        clicked: None,
        window: None,
    });
    bild(&mut ws, &ctx, vec![]);
    assert!(ws.active_tab().state.profile_pick.is_some(), "läuft weiter");
    // Das Plug-in beginnt zu wählen: Die Profilwahl endet samt Fenster.
    ws.plugins.dialogs[0].picking = Some("skizze".into());
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.dialogs[0].picking.as_deref(), Some("skizze"));
    let tab = ws.active_tab();
    assert!(tab.state.model_pick.is_some(), "Plug-in wählt");
    assert!(tab.state.profile_pick.is_none(), "Profilwahl zu Ende");
    assert!(tab.dialog.is_none(), "„Skizze extrudieren“ abgebrochen");

    // Ebenso „Skizze erstellen“ (Wahl der Skizzenebene).
    ws.plugins.dialogs[0].cancel_pick();
    bild(&mut ws, &ctx, vec![]);
    ws.active_tab_mut().state.start_create_sketch().unwrap();
    assert!(ws.active_tab().state.pending_pick.is_some());
    bild(&mut ws, &ctx, vec![]);
    ws.plugins.dialogs[0].picking = Some("skizze".into());
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, vec![]);
    assert!(ws.active_tab().state.pending_pick.is_none());
    assert!(ws.active_tab().state.model_pick.is_some());
    assert_eq!(ws.plugins.dialogs[0].picking.as_deref(), Some("skizze"));
}

/// Bei offener Skizze ist der Wahlknopf gesperrt und nennt den Grund.
#[test]
fn pick_disabled_while_sketch_open() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let scope = ParamScope::default();
        let env = DialogEnv {
            scope: &scope,
            model_read: true,
            sketch_open: true,
            package_dir: None,
        };
        let mut d = skizzen_feld();
        bild_mit(&ctx, &mut d, vec![], &env);
        let (_, seen) = bild_mit(&ctx, &mut d, vec![], &env);
        assert!(
            find(&seen, "Erst die Skizze fertig stellen.").is_some(),
            "{}",
            join(&seen)
        );
        let knopf = mitte(&seen, &planora_i18n::tr!("plugin-pick-select"));
        assert_eq!(klick_mit(&ctx, &mut d, knopf, &env), vec![]);
        assert_eq!(d.picking, None);
    });
    // Im Arbeitsbereich: offene Skizze im aktiven Tab ⇒ kein Wahlmodus.
    let (mut ws, ctx) = modellrecht_arbeitsbereich("skizze-offen");
    let s = &mut ws.active_tab_mut().state;
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    ws.plugins.dialogs[0].picking = Some("skizze".into());
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.dialogs[0].picking, None);
    assert!(ws.active_tab().state.model_pick.is_none());
    assert!(
        ws.active_tab().state.sketch_session.is_some(),
        "Skizze bleibt offen"
    );
}

/// Ein anderer Befehl beendet „Im Modell wählen“ ohne Ereignis; der Klick in die Ansicht geht
/// an den neuen Befehl.
#[test]
fn another_command_ends_the_plugin_pick() {
    let (mut ws, ctx) = waehlender_arbeitsbereich("anderer-befehl");
    ws.active_tab_mut().state.start_create_sketch().unwrap();
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(
        ws.plugins.dialogs[0].picking, None,
        "Dialog wählt nicht mehr"
    );
    assert_eq!(ws.active_tab().state.model_pick, None);
    assert_eq!(
        ws.plugins.dialogs[0].values.get("skizze"),
        Some(&FieldValue::Picked(Picked::None)),
        "Wert unverändert"
    );
    // Der Klick auf (11, 11, 0) trifft eine Grundebene: „Skizze erstellen“ legt die
    // Skizze an (statt dass „Im Modell wählen“ ihn schluckt).
    let ansicht = kontext();
    let s = &mut ws.active_tab_mut().state;
    ansicht_bild(&ansicht, s, vec![]);
    let at = s
        .camera()
        .project(
            glam::Vec3::new(11.0, 11.0, 0.0),
            glam::Vec2::new(1920.0, 1080.0),
        )
        .unwrap();
    ansicht_klick(&ansicht, s, Pos2::new(at.x, at.y));
    assert!(s.pending_pick.is_none(), "Wahl beendet");
    assert!(s.sketch_session.is_some(), "Skizze offen: {:?}", s.message);
    // Nach dem Beenden der Skizze kann das Plug-in wieder wählen (bei offener Skizze ist der
    // Knopf gesperrt).
    ws.active_tab_mut().state.close_sketch();
    bild(&mut ws, &ctx, vec![]);
    ws.plugins.dialogs[0].picking = Some("skizze".into());
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, vec![]);
    assert!(ws.active_tab().state.model_pick.is_some());
}

/// Ein Tabwechsel beendet „Im Modell wählen“; in keinem Tab bleibt ein Wahlmodus.
#[test]
fn switching_tabs_ends_the_plugin_pick() {
    let (mut ws, ctx) = waehlender_arbeitsbereich("tabwechsel");
    let neu = ws.new_tab();
    ws.activate(neu);
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.dialogs[0].picking, None);
    assert!(ws.tabs.iter().all(|t| t.state.model_pick.is_none()));
}

/// Läuft der Inhalt eines Dialogs zweimal im selben Bild (abgedockt), gibt ein Klick auf den
/// Wahlknopf trotzdem genau ein Ergebnis.
#[test]
fn pick_toggle_survives_two_runs_per_frame() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let scope = ParamScope::default();
        let env = DialogEnv {
            scope: &scope,
            model_read: true,
            sketch_open: false,
            package_dir: None,
        };
        let mut d = skizzen_feld();
        let rect = Rect::from_min_size(Pos2::new(100.0, 100.0), vec2(400.0, 200.0));
        // Ein Bild, in dem der Inhalt `laeufe`-mal an derselben Stelle läuft.
        let bild2 = |d: &mut OpenPluginDialog, events: Vec<Event>, laeufe: usize| {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
                events,
                ..Default::default()
            };
            let out = ctx.run_ui(raw, |ui| {
                d.begin_frame();
                for _ in 0..laeufe {
                    let mut bad = false;
                    // Ein frischer Ui mit gleicher Kennung je Lauf: dieselben Knöpfe, derselbe
                    // Klick (wie die mehrfach laufende Closure eines abgedockten Fensters).
                    let lauf = egui::UiBuilder::new()
                        .max_rect(rect)
                        .layer_id(egui::LayerId::new(
                            egui::Order::Middle,
                            egui::Id::unique("lage"),
                        ));
                    let mut inner = egui::Ui::new(ui.ctx().clone(), egui::Id::unique("lauf"), lauf);
                    plugin_dialog::content(&mut inner, d, &probe_texte, &env, &mut bad);
                }
            });
            let seen = collect_seen(&out.shapes);
            out.drop_without_applying_deltas();
            seen
        };
        bild2(&mut d, vec![], 2);
        let seen = bild2(&mut d, vec![], 2);
        let knopf = mitte(&seen, &planora_i18n::tr!("plugin-pick-select"));
        for e in druck(knopf) {
            bild2(&mut d, e, 2);
        }
        assert_eq!(
            d.picking.as_deref(),
            Some("skizze"),
            "an, nicht an und wieder aus"
        );
        for e in druck(knopf) {
            bild2(&mut d, e, 2);
        }
        assert_eq!(d.picking, None, "zweiter Klick: aus");
    });
}

/// Eine ungültige Zahl in einer zugeklappten Gruppe sperrt „OK“ weiter.
#[test]
fn invalid_number_in_collapsed_group_blocks_ok() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let mut d = dialog_mit(vec![
            feld(
                "mehr",
                "",
                FieldKind::Group(("probe-gruppe".into(), true, vec!["breite".into()])),
            ),
            feld(
                "breite",
                "probe-breite",
                FieldKind::Number(NumberField {
                    value: 1.0,
                    unit: Unit::Length,
                    formula: "Unbekannt * 2".into(),
                }),
            ),
        ]);
        dialog_bild(&ctx, &mut d, vec![]);
        let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
        assert!(
            find(&seen, "Breite").is_none(),
            "zugeklappt: {}",
            join(&seen)
        );
        let ok = mitte(&seen, "OK");
        assert_eq!(dialog_klick(&ctx, &mut d, ok), vec![], "OK gesperrt");
    });
}

// ---- Vorschau im Dialog (Plug-ins Etappe 3, Task 14) ---------------------------------------

#[test]
fn dialog_shows_preview_once_built() {
    let (mut ws, ctx) = arbeitsbereich("vorschau", &["test-faelle"]);
    ws.plugins.host.run_command(FAELLE, "bausteine");
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, vec![]);
    let d = &ws.plugins.dialogs[0];
    let p = d.preview("vorschau").expect("Vorschau gebaut");
    assert_eq!(p.store.len(), 4);
    assert_eq!(p.builds, 1, "nicht je Bild neu gebaut");
    assert!(p.cache.get("vorschau").is_some(), "Netz gezeichnet");
    assert!(d.preview("name").is_none());
}

#[test]
fn preview_follows_dialog_replace() {
    use planora_plugin_api::draw::{Color, ColorRole, Element, Geometry, Style, Units, Writer};
    let (mut ws, ctx) = arbeitsbereich("vorschau-ersetzen", &["test-faelle"]);
    ws.plugins.host.run_command(FAELLE, "bausteine");
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, vec![]);
    let linie = |n: u64| Element {
        id: n,
        style: Style {
            color: Color::Role(ColorRole::Foreground),
            width: 1.0,
            width_units: Units::Screen,
            dashed: false,
            fill: None,
        },
        geometry: Geometry::Line {
            a: [0.0, 0.0],
            b: [n as f64, 1.0],
        },
    };
    let mut spec = ws.plugins.dialogs[0].spec.clone();
    let feld = |spec: &mut Dialog, bytes: Vec<u8>| {
        for f in &mut spec.fields {
            if f.id == "vorschau" {
                f.kind = FieldKind::Preview((120, bytes.clone()));
            }
        }
    };
    // Gleiche Bytes: dieselbe Welt.
    ws.plugins.dialogs[0].reopen(spec.clone());
    assert_eq!(ws.plugins.dialogs[0].preview("vorschau").unwrap().builds, 1);
    // Neue Bytes mit zwei Elementen: neu gebaut.
    feld(&mut spec, Writer::from(&[linie(1), linie(2)]).finish());
    ws.plugins.dialogs[0].reopen(spec);
    bild(&mut ws, &ctx, vec![]);
    let p = ws.plugins.dialogs[0].preview("vorschau").unwrap();
    assert_eq!(p.store.len(), 2);
    assert_eq!(p.builds, 2);
}

/// Dasselbe Ersetzen über den echten Weg: Das Plug-in öffnet den Dialog mit gleicher id noch
/// einmal (`HostEvent::OpenDialog` → `reopen`). Gleiche Bytes ändern nichts, neue bauen neu.
#[test]
fn preview_follows_plugin_reopen() {
    let (mut ws, ctx) = arbeitsbereich("vorschau-host", &["test-faelle"]);
    ws.plugins.host.run_command(FAELLE, "bausteine");
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, vec![]);
    let stand = |ws: &Workspace| {
        let p = ws.plugins.dialogs[0].preview("vorschau").unwrap();
        (p.store.len(), p.builds, p.revision)
    };
    assert_eq!(stand(&ws), (4, 1, 1));
    // Gleiche Bytes: nichts neu.
    ws.plugins.host.run_command(FAELLE, "bausteine");
    for _ in 0..20 {
        bild(&mut ws, &ctx, vec![]);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(ws.plugins.dialogs.len(), 1);
    assert_eq!(stand(&ws), (4, 1, 1));
    // Andere Bytes: neu gebaut, genau einmal.
    ws.plugins.host.run_command(FAELLE, "vorschau-zwei");
    let start = Instant::now();
    while stand(&ws).0 != 2 {
        bild(&mut ws, &ctx, vec![]);
        assert!(start.elapsed() < Duration::from_secs(30), "kein Ersetzen");
        std::thread::sleep(Duration::from_millis(10));
    }
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(stand(&ws), (2, 2, 2));
}

fn png_bytes() -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, 4, 4);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().unwrap();
        w.write_image_data(&[255u8; 64]).unwrap();
    }
    out
}

/// Ob ein Bild mit einer geladenen Textur (nicht der Schrift) gezeichnet wurde.
fn textur_gezeichnet(shapes: &[egui::epaint::ClippedShape]) -> bool {
    fn hat(s: &egui::Shape) -> bool {
        match s {
            egui::Shape::Mesh(m) => m.texture_id != egui::TextureId::Managed(0),
            egui::Shape::Vec(v) => v.iter().any(hat),
            _ => false,
        }
    }
    shapes.iter().any(|c| hat(&c.shape))
}

/// Ein Bild aus dem Paket in der Vorschau wird gezeichnet; ohne Paketordner nicht.
#[test]
fn preview_draws_package_images() {
    use planora_plugin_api::draw::{Color, ColorRole, Element, Geometry, Style, Units, Writer};
    let dir = common::temp_root("vorschau-bild");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("bild.png"), png_bytes()).unwrap();
    let bild_el = Element {
        id: 0,
        style: Style {
            color: Color::Role(ColorRole::Foreground),
            width: 1.0,
            width_units: Units::Screen,
            dashed: false,
            fill: None,
        },
        geometry: Geometry::Image {
            path: "bild.png".into(),
            min: [0.0, 0.0],
            size: [10.0, 10.0],
        },
    };
    let bytes = Writer::from(&[bild_el]).finish();
    let feld = Field {
        id: "v".into(),
        label_key: "k".into(),
        kind: FieldKind::Preview((120, bytes)),
    };
    let scope = ParamScope::default();
    let lauf = |paket: Option<&PathBuf>| {
        let ctx = kontext();
        let mut d = dialog_mit(vec![feld.clone()]);
        let env = DialogEnv {
            scope: &scope,
            model_read: false,
            sketch_open: false,
            package_dir: paket,
        };
        let raw = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
            ..Default::default()
        };
        let mut gezeichnet = false;
        for _ in 0..3 {
            let out = ctx.run_ui(raw(), |ui| {
                plugin_dialog::show(ui.ctx(), &mut d, &probe_texte, &env);
            });
            gezeichnet |= textur_gezeichnet(&out.shapes);
            out.drop_without_applying_deltas();
        }
        gezeichnet
    };
    assert!(lauf(Some(&dir)), "Bild fehlt");
    assert!(!lauf(None), "ohne Paket kein Bild");
}

#[test]
fn non_finite_start_values_become_zero() {
    let mut spec = beschreibung();
    spec.fields = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 4.5]
        .iter()
        .enumerate()
        .map(|(i, &value)| {
            feld(
                &format!("n{i}"),
                "probe-anzahl",
                FieldKind::Number(NumberField {
                    value,
                    unit: Unit::None,
                    formula: String::new(),
                }),
            )
        })
        .collect();
    let d = OpenPluginDialog::new("planora.probe", spec);
    let werte: Vec<f64> = d
        .all_values()
        .into_iter()
        .map(|(_, v)| match v {
            FieldValue::Number((x, _)) => x,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(werte, vec![0.0, 0.0, 0.0, 4.5]);
}

#[test]
fn long_labels_wrap() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let lang = "Dies ist eine sehr lange Beschriftung eines Felds, die in keiner Zeile neben das Eingabefeld passt und deshalb umbrechen muss ";
        let lang = lang.repeat(2);
        let mut spec = beschreibung();
        spec.fields = vec![
            feld("name", &lang, FieldKind::Text(String::new())),
            feld("laut", "probe-laut", FieldKind::Toggle(false)),
        ];
        let mut d = OpenPluginDialog::new("planora.probe", spec);
        dialog_bild(&ctx, &mut d, vec![]);
        let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
        let label = find(&seen, lang.trim_end()).or_else(|| find(&seen, &lang));
        let label = label.unwrap_or_else(|| panic!("Beschriftung fehlt: {}", join(&seen)));
        assert!(label.rect.width() <= 281.0, "bricht um: {:?}", label.rect);
        assert!(label.rect.height() > 40.0, "mehrzeilig: {:?}", label.rect);
        // „OK“ und „Abbrechen“ bleiben im Bild (1920 x 1080).
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0));
        for t in ["OK", "Abbrechen"] {
            let s = find(&seen, t).unwrap_or_else(|| panic!("„{t}“ fehlt: {}", join(&seen)));
            assert!(screen.contains_rect(s.rect), "{t}: {:?}", s.rect);
        }
    });
}

#[test]
fn close_icon_cancels() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let mut d = OpenPluginDialog::new("planora.probe", beschreibung());
        dialog_bild(&ctx, &mut d, vec![]);
        let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
        let glyph = planora_app::icons::glyph(planora_app::icons::Icon::Close).to_string();
        let x = find(&seen, &glyph).unwrap_or_else(|| panic!("Schließen fehlt: {}", join(&seen)));
        let events = dialog_klick(&ctx, &mut d, x.rect.center());
        assert_eq!(events, vec![DialogEvent::Cancel]);
    });
}

#[test]
fn huge_numbers_show_scientific() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        for (value, text) in [(1e300, "1e300"), (1.5e20, "1,5e20"), (2e-12, "2e-12")] {
            let mut spec = beschreibung();
            spec.fields = vec![feld(
                "n",
                "probe-anzahl",
                FieldKind::Number(NumberField {
                    value,
                    unit: Unit::None,
                    formula: String::new(),
                }),
            )];
            let mut d = OpenPluginDialog::new("planora.probe", spec);
            dialog_bild(&ctx, &mut d, vec![]);
            let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
            assert!(find(&seen, text).is_some(), "{text}: {}", join(&seen));
            // Der Text liest sich wieder als derselbe Wert.
            let (v, _) =
                plugin_dialog::resolve_number(text, ParamUnit::Number, &ParamScope::default())
                    .unwrap();
            assert_eq!(v, value);
        }
        // Gewöhnliche Zahlen bleiben wie bisher.
        let mut d = OpenPluginDialog::new("planora.probe", beschreibung());
        dialog_bild(&ctx, &mut d, vec![]);
        let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
        assert!(find(&seen, "2,5").is_some(), "{}", join(&seen));
    });
}

/// Riesenzahlen bei einem Längenfeld in Zoll: der Text steht in der Anzeigeeinheit und liest sich
/// als derselbe Wert in mm zurück (Hin- und Rückweg).
#[test]
fn huge_length_in_inches_round_trips() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        with_unit(DisplayUnit::Zoll, || {
            let ctx = kontext();
            // 2,54e20 mm = 1e19 Zoll.
            let mm = 2.54e20;
            let mut d = dialog_mit(vec![feld("laenge", "probe-breite", zahl(mm, Unit::Length))]);
            dialog_bild(&ctx, &mut d, vec![]);
            let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
            assert!(find(&seen, "1e19").is_some(), "{}", join(&seen));
            assert!(find(&seen, "2,54e20").is_none(), "{}", join(&seen));
            let (v, _) =
                plugin_dialog::resolve_number("1e19", ParamUnit::Length, &ParamScope::default())
                    .unwrap();
            assert!((v - mm).abs() <= mm * 1e-12, "{v}");
        });
    });
}

// ---- Restpunkte Task 9: Dialoge ---------------------------------------------------------------

/// Zeichenbefehle mit `n` Linien für ein Vorschaufeld.
fn linien_bytes(n: u64) -> Vec<u8> {
    use planora_plugin_api::draw::{Color, ColorRole, Element, Geometry, Style, Units, Writer};
    let linie = |i: u64| Element {
        id: i,
        style: Style {
            color: Color::Role(ColorRole::Foreground),
            width: 1.0,
            width_units: Units::Screen,
            dashed: false,
            fill: None,
        },
        geometry: Geometry::Line {
            a: [0.0, 0.0],
            b: [i as f64, 1.0],
        },
    };
    let els: Vec<Element> = (1..=n).map(linie).collect();
    Writer::from(&els).finish()
}

/// Ein Bild nur mit dem Dialog `d`; liefert die gezeichneten Formen (statt der Texte).
fn bild_formen(
    ctx: &egui::Context,
    d: &mut OpenPluginDialog,
    events: Vec<Event>,
) -> Vec<egui::epaint::ClippedShape> {
    let scope = ParamScope::default();
    let env = DialogEnv {
        scope: &scope,
        model_read: false,
        sketch_open: false,
        package_dir: None,
    };
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        events,
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| {
        plugin_dialog::show(ui.ctx(), d, &probe_texte, &env);
    });
    let shapes = out.shapes.clone();
    out.drop_without_applying_deltas();
    shapes
}

/// Alle gefüllten Rechtecke der Formen mit der Füllfarbe `fill`.
fn fuellungen(shapes: &[egui::epaint::ClippedShape], fill: egui::Color32) -> Vec<Rect> {
    fn walk(s: &egui::epaint::Shape, fill: egui::Color32, out: &mut Vec<Rect>) {
        match s {
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, fill, out)),
            egui::epaint::Shape::Rect(r) if r.fill == fill => out.push(r.rect),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for c in shapes {
        walk(&c.shape, fill, &mut out);
    }
    out
}

/// Wählt das Plug-in im Modell, enden das Bearbeiten-Fenster mit Profilwahl und seine Wahl wie
/// mit Esc (E2-032); ein Bearbeiten-Fenster ohne Profilwahl bleibt offen.
#[test]
fn edit_window_with_plugin_dialog() {
    use planora_app::feature_dialog::FeatureDialog;
    let (mut ws, ctx) = modellrecht_arbeitsbereich("bearbeiten-fenster");
    let tab = ws.active_tab_mut();
    let s = &mut tab.state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 10.0))
        .unwrap();
    s.close_sketch();
    let koerper = s.extrude_sketch(sk, 0, 10.0).unwrap();
    // Zuerst ein Bearbeiten-Fenster ohne Profilwahl (ein Quader): bleibt offen.
    let quader = s
        .create_box(planora_math::DVec3::new(5.0, 5.0, 5.0))
        .unwrap();
    tab.feature_dialog = FeatureDialog::new(&tab.state, quader);
    assert!(tab.feature_dialog.is_some());
    bild(&mut ws, &ctx, vec![]);
    ws.plugins.dialogs[0].picking = Some("skizze".into());
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, vec![]);
    assert!(ws.active_tab().state.model_pick.is_some(), "Plug-in wählt");
    assert!(
        ws.active_tab().feature_dialog.is_some(),
        "Fenster ohne Profilwahl bleibt"
    );
    ws.plugins.dialogs[0].cancel_pick();
    bild(&mut ws, &ctx, vec![]);
    // Jetzt das Bearbeiten der Extrusion mit Profilwahl.
    let tab = ws.active_tab_mut();
    tab.feature_dialog = FeatureDialog::new(&tab.state, koerper);
    assert!(
        tab.feature_dialog
            .as_ref()
            .is_some_and(FeatureDialog::picks_profiles)
    );
    tab.state.profile_pick = Some(planora_app::state::ProfilePick {
        sketch: sk,
        selected: vec![0],
        hover: Vec::new(),
        clicked: None,
        window: None,
    });
    bild(&mut ws, &ctx, vec![]);
    assert!(ws.active_tab().state.profile_pick.is_some(), "läuft weiter");
    ws.plugins.dialogs[0].picking = Some("skizze".into());
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, vec![]);
    let tab = ws.active_tab();
    assert!(tab.state.model_pick.is_some(), "Plug-in wählt");
    assert!(tab.state.profile_pick.is_none(), "Profilwahl zu Ende");
    assert!(tab.feature_dialog.is_none(), "Bearbeiten-Fenster zu");
    assert_eq!(ws.plugins.dialogs[0].picking.as_deref(), Some("skizze"));
}

/// Dasselbe mit dem Fenster einer Konstruktionsebene (Auswahlfeld samt Fenster enden).
#[test]
fn plane_window_with_plugin_dialog() {
    use planora_app::plane_dialog::PlaneCommand;
    let (mut ws, ctx) = modellrecht_arbeitsbereich("ebenen-fenster");
    planora_app::app::open_construct(
        &mut ws,
        planora_app::construct_dialog::ConstructMethod::Plane(PlaneCommand::Offset),
    );
    let tab = ws.active_tab_mut();
    assert!(
        tab.construct_dialog
            .as_ref()
            .and_then(planora_app::construct_dialog::ConstructDialog::plane)
            .is_some()
    );
    let mut d = tab
        .construct_dialog
        .take()
        .and_then(planora_app::construct_dialog::ConstructDialog::into_plane)
        .unwrap();
    let _ = d.sync(&mut tab.state);
    tab.construct_dialog = Some(d.into());
    assert!(
        tab.state.plane_pick.is_some(),
        "Auswahl des Ebenen-Fensters"
    );
    bild(&mut ws, &ctx, vec![]);
    assert!(
        ws.active_tab()
            .construct_dialog
            .as_ref()
            .and_then(planora_app::construct_dialog::ConstructDialog::plane)
            .is_some(),
        "läuft weiter"
    );
    ws.plugins.dialogs[0].picking = Some("skizze".into());
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, vec![]);
    let tab = ws.active_tab();
    assert!(tab.state.model_pick.is_some(), "Plug-in wählt");
    assert!(tab.state.plane_pick.is_none(), "Ebenenwahl zu Ende");
    assert!(
        tab.construct_dialog
            .as_ref()
            .and_then(planora_app::construct_dialog::ConstructDialog::plane)
            .is_none(),
        "Ebenen-Fenster zu"
    );
    assert_eq!(ws.plugins.dialogs[0].picking.as_deref(), Some("skizze"));
}

/// Wechselt die Anzeigeeinheit, schreibt sich ein unberührtes Längenfeld in der neuen Einheit
/// neu; sein Wert bleibt, ans Plug-in geht nichts (E2-030).
#[test]
fn unit_switch_rewrites_untouched_field() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let mut d = dialog_mit(vec![feld(
            "laenge",
            "probe-breite",
            zahl(50.8, Unit::Length),
        )]);
        let (_, seen) = with_unit(DisplayUnit::Millimeter, || {
            dialog_bild(&ctx, &mut d, vec![]);
            dialog_bild(&ctx, &mut d, vec![])
        });
        assert!(find(&seen, "50,8").is_some(), "{}", join(&seen));
        let (ereignis, seen) = with_unit(DisplayUnit::Zoll, || {
            dialog_bild(&ctx, &mut d, vec![]);
            dialog_bild(&ctx, &mut d, vec![])
        });
        assert!(ereignis.is_none(), "{ereignis:?}");
        assert!(find(&seen, "2").is_some(), "neu in Zoll: {}", join(&seen));
        assert!(find(&seen, "50,8").is_none(), "{}", join(&seen));
        // Der Wert ist derselbe geblieben: zurück in mm steht wieder „50,8“, „OK“ meldet 50,8.
        let (_, seen) = with_unit(DisplayUnit::Millimeter, || {
            dialog_bild(&ctx, &mut d, vec![]);
            dialog_bild(&ctx, &mut d, vec![])
        });
        assert!(find(&seen, "50,8").is_some(), "{}", join(&seen));
        assert_eq!(
            d.all_values(),
            vec![(
                "laenge".to_string(),
                FieldValue::Number((50.8, String::new()))
            )]
        );
    });
}

/// Ein getippter Text bleibt beim Wechsel der Einheit stehen und gilt in der Einheit, in der er
/// getippt wurde; erst ohne Eingabefokus schreibt er sich in der neuen Einheit neu (E2-030).
#[test]
fn unit_switch_keeps_edited_text() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let mut d = dialog_mit(vec![feld(
            "laenge",
            "probe-breite",
            zahl(50.8, Unit::Length),
        )]);
        let labels = ["Breite"];
        let (_, seen) = with_unit(DisplayUnit::Millimeter, || {
            dialog_bild(&ctx, &mut d, vec![])
        });
        let feld_mitte = spalte(&seen, &labels, "Breite", 30.0);
        // In mm tippen: „3“.
        let got = with_unit(DisplayUnit::Millimeter, || {
            let mut got = dialog_klick(&ctx, &mut d, feld_mitte);
            dialog_bild(&ctx, &mut d, vec![taste(Key::A, Modifiers::COMMAND)]);
            got.extend(dialog_bild(&ctx, &mut d, vec![Event::Text("3".into())]).0);
            got
        });
        assert_eq!(
            got,
            vec![DialogEvent::Changed((
                "laenge".into(),
                FieldValue::Number((3.0, String::new()))
            ))]
        );
        // Einheit wechselt bei offenem Feld: Text und Wert bleiben, nichts geht ans Plug-in.
        let (ereignis, seen) = with_unit(DisplayUnit::Zoll, || {
            dialog_bild(&ctx, &mut d, vec![]);
            dialog_bild(&ctx, &mut d, vec![])
        });
        assert!(ereignis.is_none(), "{ereignis:?}");
        assert!(
            find(&seen, "3 mm").is_some(),
            "Text trägt mm: {}",
            join(&seen)
        );
        assert_eq!(
            d.all_values(),
            vec![(
                "laenge".to_string(),
                FieldValue::Number((3.0, String::new()))
            )]
        );
        // Neu getippt gilt in der neuen Einheit: „2“ sind 2 Zoll.
        with_unit(DisplayUnit::Zoll, || {
            dialog_bild(&ctx, &mut d, vec![taste(Key::A, Modifiers::COMMAND)]);
        });
        let got = with_unit(DisplayUnit::Zoll, || {
            dialog_bild(&ctx, &mut d, vec![Event::Text("2".into())]).0
        });
        let Some(DialogEvent::Changed((_, FieldValue::Number((v, _))))) = got else {
            panic!("{got:?}");
        };
        assert!((v - 50.8).abs() < 1e-9, "{v}");
        // Ohne Eingabefokus (Klick daneben) steht der Wert in der neuen Einheit da.
        let seen = with_unit(DisplayUnit::Zoll, || {
            dialog_klick(&ctx, &mut d, Pos2::new(5.0, 5.0));
            dialog_bild(&ctx, &mut d, vec![]).1
        });
        assert!(find(&seen, "2").is_some(), "{}", join(&seen));
    });
}

/// Eine Formel in mm behält beim Wechsel auf Zoll ihren Wert: Sie trägt „mm“ ausdrücklich, Anzeige
/// und Übernahme stimmen überein (Fix-Runde 1, E2-030).
#[test]
fn unit_switch_marks_formula_with_old_unit() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let mut d = dialog_mit(vec![feld(
            "laenge",
            "probe-breite",
            zahl(50.8, Unit::Length),
        )]);
        let labels = ["Breite"];
        let (_, seen) = with_unit(DisplayUnit::Millimeter, || {
            dialog_bild(&ctx, &mut d, vec![])
        });
        let at = spalte(&seen, &labels, "Breite", 30.0);
        with_unit(DisplayUnit::Millimeter, || {
            dialog_klick(&ctx, &mut d, at);
            dialog_bild(&ctx, &mut d, vec![taste(Key::A, Modifiers::COMMAND)]);
            let got = dialog_bild(&ctx, &mut d, vec![Event::Text("10+5".into())]).0;
            let Some(DialogEvent::Changed((_, FieldValue::Number((v, f))))) = got else {
                panic!("{got:?}");
            };
            assert_eq!((v, f.as_str()), (15.0, "10+5"));
        });
        let (ereignis, seen) = with_unit(DisplayUnit::Zoll, || {
            dialog_bild(&ctx, &mut d, vec![]);
            dialog_bild(&ctx, &mut d, vec![])
        });
        assert!(ereignis.is_none(), "{ereignis:?}");
        let text = d.number_texts.get("laenge").cloned().unwrap();
        assert!(text.contains("mm"), "{text} / {}", join(&seen));
        assert!(!d.has_invalid_number(&ParamScope::default()));
        // Der Wert ist 15 mm geblieben; weitertippen rechnet mit der Einheit des Texts.
        let (v, _) = with_unit(DisplayUnit::Zoll, || {
            plugin_dialog::resolve_number(&text, ParamUnit::Length, &ParamScope::default())
        })
        .unwrap();
        assert!((v - 15.0).abs() < 1e-9, "{text}: {v}");
        assert_eq!(
            d.all_values(),
            vec![(
                "laenge".to_string(),
                FieldValue::Number((15.0, "10+5".to_string()))
            )]
        );
    });
}

/// Der Klappzustand einer Gruppe gilt für eine Öffnung des Dialogs: Wer ihn schließt und neu
/// öffnet, sieht die Gruppe wieder wie das Plug-in sie beschreibt (E2-031).
#[test]
fn group_fold_reset_on_close() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let felder = || {
            vec![
                feld("laut", "probe-laut", FieldKind::Toggle(false)),
                feld(
                    "mehr",
                    "",
                    FieldKind::Group(("probe-gruppe".into(), true, vec!["name".into()])),
                ),
                feld("name", "probe-name", FieldKind::Text("Dennis".into())),
            ]
        };
        let mut d = dialog_mit(felder());
        let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
        assert!(find(&seen, "Dennis").is_none(), "{}", join(&seen));
        // Aufklappen.
        dialog_klick(&ctx, &mut d, mitte(&seen, "Mehr Optionen"));
        dialog_bild(&ctx, &mut d, vec![]);
        let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
        assert!(find(&seen, "Dennis").is_some(), "offen: {}", join(&seen));
        // Schließen („Abbrechen“) und neu öffnen: wieder zugeklappt.
        let got = dialog_klick(&ctx, &mut d, mitte(&seen, "Abbrechen"));
        assert_eq!(got, vec![DialogEvent::Cancel]);
        let mut neu = dialog_mit(felder());
        dialog_bild(&ctx, &mut neu, vec![]);
        let (_, seen) = dialog_bild(&ctx, &mut neu, vec![]);
        assert!(find(&seen, "Mehr Optionen").is_some(), "{}", join(&seen));
        assert!(find(&seen, "Dennis").is_none(), "zu: {}", join(&seen));
    });
}

/// Die Vorschau baut ihr Netz im Dunkelmodus beim ersten Bild gleich für das richtige Thema und
/// nur einmal (E3-030).
#[test]
fn preview_builds_once_in_dark_mode() {
    let ctx = kontext();
    assert!(ctx.global_style().visuals.dark_mode, "dunkles Thema");
    let mut d = dialog_mit(vec![feld(
        "vorschau",
        "probe-name",
        FieldKind::Preview((120, linien_bytes(3))),
    )]);
    for _ in 0..3 {
        bild_formen(&ctx, &mut d, vec![]);
    }
    let p = d.preview("vorschau").expect("Vorschau");
    assert!(p.cache.dark(), "Netz für das dunkle Thema");
    assert_eq!(p.cache.layer_builds(), 1, "Ebene nur einmal gebaut");
    assert!(p.cache.get("vorschau").is_some());
}

/// Die Vorschau ist so breit wie die Wertespalte (wie ein Textfeld), nicht breiter und nicht
/// links davon in der Beschriftungsspalte (E3-047).
#[test]
fn preview_uses_value_column_width() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let ctx = kontext();
        let mut d = dialog_mit(vec![
            feld("name", "probe-name", FieldKind::Text(String::new())),
            feld(
                "vorschau",
                "probe-anzahl",
                FieldKind::Preview((120, linien_bytes(3))),
            ),
        ]);
        bild_formen(&ctx, &mut d, vec![]);
        let shapes = bild_formen(&ctx, &mut d, vec![]);
        let fuell = ctx.global_style().visuals.extreme_bg_color;
        let rects = fuellungen(&shapes, fuell);
        let vorschau = rects
            .iter()
            .find(|r| (r.height() - 120.0).abs() < 0.5)
            .unwrap_or_else(|| panic!("Vorschau fehlt: {rects:?}"));
        let text = rects
            .iter()
            .find(|r| r.height() < 40.0)
            .unwrap_or_else(|| panic!("Textfeld fehlt: {rects:?}"));
        assert!(
            (vorschau.min.x - text.min.x).abs() < 0.5,
            "{vorschau:?} {text:?}"
        );
        assert!(
            (vorschau.max.x - text.max.x).abs() < 0.5,
            "{vorschau:?} {text:?}"
        );
        // Im Fenster, rechts der Beschriftungen.
        let (_, seen) = dialog_bild(&ctx, &mut d, vec![]);
        let label = find(&seen, "Anzahl").unwrap().rect.max.x;
        assert!(vorschau.min.x > label, "{vorschau:?} {label}");
    });
}

/// Schreibweisen, die der Formelleser nicht kennt („1e3“, „5.“), bleiben beim Wechsel gültig und
/// behalten ihren Wert; der Weg mm → Zoll → mm ergibt denselben Wert ohne doppelte Einheit.
#[test]
fn unit_switch_exotic_numbers_and_round_trip() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        for (tippe, mm) in [("1e3", 1000.0), ("5.", 5.0), ("12", 12.0)] {
            let ctx = kontext();
            let mut d = dialog_mit(vec![feld(
                "laenge",
                "probe-breite",
                zahl(50.8, Unit::Length),
            )]);
            let (_, seen) = with_unit(DisplayUnit::Millimeter, || {
                dialog_bild(&ctx, &mut d, vec![])
            });
            let at = spalte(&seen, &["Breite"], "Breite", 30.0);
            with_unit(DisplayUnit::Millimeter, || {
                dialog_klick(&ctx, &mut d, at);
                dialog_bild(&ctx, &mut d, vec![taste(Key::A, Modifiers::COMMAND)]);
                dialog_bild(&ctx, &mut d, vec![Event::Text(tippe.into())]);
            });
            let scope = ParamScope::default();
            with_unit(DisplayUnit::Zoll, || {
                dialog_bild(&ctx, &mut d, vec![]);
                dialog_bild(&ctx, &mut d, vec![]);
            });
            let text = d.number_texts.get("laenge").cloned().unwrap();
            assert!(!d.has_invalid_number(&scope), "{tippe}: ungültig: {text}");
            let (v, _) = with_unit(DisplayUnit::Zoll, || {
                plugin_dialog::resolve_number(&text, ParamUnit::Length, &scope)
            })
            .unwrap();
            assert!((v - mm).abs() < 1e-9, "{tippe}: {text} = {v}");
            // Zurück auf mm: derselbe Wert, die Einheit steht nicht doppelt.
            with_unit(DisplayUnit::Millimeter, || {
                dialog_bild(&ctx, &mut d, vec![]);
                dialog_bild(&ctx, &mut d, vec![]);
            });
            let text = d.number_texts.get("laenge").cloned().unwrap();
            assert!(!d.has_invalid_number(&scope), "{tippe}: ungültig: {text}");
            assert!(text.matches("mm").count() <= 1, "{text}");
            assert!(!text.contains("in"), "{text}");
            let (v, _) = with_unit(DisplayUnit::Millimeter, || {
                plugin_dialog::resolve_number(&text, ParamUnit::Length, &scope)
            })
            .unwrap();
            assert!((v - mm).abs() < 1e-9, "{tippe}: {text} = {v}");
            assert_eq!(
                d.all_values().first().map(|(_, v)| v.clone()),
                Some(FieldValue::Number((mm, String::new())))
            );
        }
    });
}
