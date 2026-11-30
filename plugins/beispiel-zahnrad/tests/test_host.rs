//! Die Tests des Beispiel-Plug-ins `beispiel-zahnrad` mit dem Test-Host des SDK (Feature
//! `test-host`): so prüft ein Plug-in-Entwickler seine Befehle, Dialoge, Jobs und den Verlauf, ohne
//! das Programm zu starten (`cargo test`).
//!
//! Das Plug-in hält seinen Zustand in `static`-Werten (wie ein Plug-in in einer Instanz des
//! Programms): Die Tests laufen darum nacheinander (`SERIELL`), nicht gleichzeitig.

use beispiel_zahnrad::Zahnrad;
use beispiel_zahnrad::csv::{self, Art};
use planora_plugin::test_host::{TestBody, TestHost};
use planora_plugin::types::{BodyRecipe, CommandContext, FieldValue, Right, StatusLevel};
use std::sync::{Mutex, MutexGuard};

static SERIELL: Mutex<()> = Mutex::new(());

/// Ein gestartetes Plug-in (englisch) mit beiden Rechten; der Wächter hält die Tests auseinander.
fn gestartet() -> (MutexGuard<'static, ()>, TestHost) {
    let wache = SERIELL.lock().unwrap_or_else(|e| e.into_inner());
    let mut host = TestHost::new()
        .with_plugin_id("planora.beispiel-zahnrad")
        .with_language("en")
        .with_texts("de", include_str!("../languages/de.ftl"))
        .with_texts("en", include_str!("../languages/en.ftl"));
    host.start(Zahnrad).unwrap();
    host.grant(Right::ModelRead);
    host.grant(Right::ModelWrite);
    (wache, host)
}

fn ohne_ziel() -> CommandContext {
    CommandContext {
        workspace: None,
        target: None,
    }
}

fn mit_ziel(id: u64) -> CommandContext {
    CommandContext {
        workspace: None,
        target: Some(id),
    }
}

fn zahl(x: f64) -> FieldValue {
    FieldValue::Number((x, String::new()))
}

/// „Zahnrad“ mit `zaehne` Zähnen (sonst die Vorgaben des Dialogs): die Kennung des neuen Körpers.
fn zahnrad(host: &mut TestHost, zaehne: f64) -> u64 {
    let vorher = host.bodies().len();
    host.run_command("zahnrad", ohne_ziel()).unwrap();
    host.set_field("zahnrad", "zaehne", zahl(zaehne)).unwrap();
    host.press_ok("zahnrad").unwrap();
    let koerper = host.bodies();
    assert_eq!(koerper.len(), vorher + 1, "ein Körper mehr");
    koerper.last().unwrap().id
}

/// Die Mitte der Extrusion (Ursprung der Ebene).
fn mitte(k: &TestBody) -> (f64, f64, f64) {
    match &k.recipe {
        BodyRecipe::Extrude(e) => e.plane.origin,
        r => panic!("Extrusion erwartet: {r:?}"),
    }
}

/// Eine Liste mit `n` Zeilen `2;20;10;<i·50>;0` unter der Kopfzeile.
fn liste(n: usize) -> String {
    let mut s = String::from("modul;zaehne;dicke;x;y\n");
    for i in 0..n {
        s.push_str(&format!("2;20;10;{};0\n", i * 50));
    }
    s
}

/// Der Text der Statuszeile (Schlüssel) und seine Stufe.
fn status(host: &TestHost) -> (StatusLevel, String) {
    let s = host.status().expect("Statuszeile");
    (s.level, s.text_key.clone())
}

#[test]
fn gegenrad_auf_eigenem_zahnrad() {
    let (_wache, mut host) = gestartet();
    let z1 = 20.0;
    let id = zahnrad(&mut host, z1);
    host.run_command("gegenrad", mit_ziel(id)).unwrap();
    let koerper = host.bodies();
    assert_eq!(koerper.len(), 2);
    // Zwei Schritte: das erste Zahnrad und das Gegenrad (je einer).
    assert_eq!(
        host.undo_labels(),
        vec!["Insert gear".to_string(), "Insert mating gear".to_string()]
    );
    // Achsabstand m·(z₁ + z₂)/2 = 2·(20 + 24)/2 = 44 mm, entlang +x, gleiche Höhe.
    let (a, b) = (mitte(&koerper[0]), mitte(&koerper[1]));
    assert!(
        (b.0 - a.0 - 2.0 * (z1 + 24.0) / 2.0).abs() < 1e-9,
        "{a:?} {b:?}"
    );
    assert_eq!((b.1, b.2), (a.1, a.2));
    // Gleiches Modul, die Zähne der Einstellung (Vorgabe 24).
    assert_eq!(
        koerper[1].props.note.as_deref(),
        Some("24 teeth, module 2 mm")
    );
    // Die Zähne greifen ineinander: Das Gegenrad ist um eine halbe Teilung gedreht (24 Zähne,
    // gerade Zahl, also genau eine halbe Teilung).
    let BodyRecipe::Extrude(e) = &koerper[1].recipe else {
        panic!("Extrusion erwartet");
    };
    let drehung = e.plane.x_dir.1.atan2(e.plane.x_dir.0);
    assert!(
        (drehung - std::f64::consts::PI / 24.0).abs() < 1e-9,
        "Drehung {drehung}"
    );
}

#[test]
fn gegenrad_zaehlt_aus_der_einstellung() {
    let (_wache, mut host) = gestartet();
    let id = zahnrad(&mut host, 30.0);
    host.set_setting("zaehne-gegenrad", "17");
    host.run_command("gegenrad", mit_ziel(id)).unwrap();
    let koerper = host.bodies();
    assert_eq!(
        koerper[1].props.note.as_deref(),
        Some("17 teeth, module 2 mm")
    );
    // 2·(30 + 17)/2 = 47; bei ungerader Zähnezahl ist keine Drehung nötig.
    assert!((mitte(&koerper[1]).0 - mitte(&koerper[0]).0 - 47.0).abs() < 1e-9);
    // Ein ungültiger Wert fällt auf die Vorgabe 24 zurück.
    host.set_setting("zaehne-gegenrad", "3");
    host.run_command("gegenrad", mit_ziel(id)).unwrap();
    assert_eq!(
        host.bodies()[2].props.note.as_deref(),
        Some("24 teeth, module 2 mm")
    );
}

#[test]
fn gegenrad_auf_fremdem_koerper_warnt() {
    let (_wache, mut host) = gestartet();
    // Ein Körper des Nutzers und einer eines anderen Plug-ins.
    for besitzer in [None, Some("x.y")] {
        let fremd = host.add_body(besitzer, "Fremd");
        host.run_command("gegenrad", mit_ziel(fremd)).unwrap();
        assert_eq!(
            status(&host),
            (StatusLevel::Warning, "gegenrad-fremd".into())
        );
    }
    // Ein eigener Körper, den das Plug-in nicht kennt (nicht über „Zahnrad“ eingefügt), und
    // ein Aufruf ohne Ziel.
    let unbekannt = host.add_body(Some("planora.beispiel-zahnrad"), "Unbekannt");
    host.run_command("gegenrad", mit_ziel(unbekannt)).unwrap();
    assert_eq!(status(&host).1, "gegenrad-fremd");
    host.run_command("gegenrad", ohne_ziel()).unwrap();
    assert_eq!(
        status(&host),
        (StatusLevel::Warning, "gegenrad-fremd".into())
    );
    // Es entstand nichts: nur die drei Körper von oben, kein Schritt.
    assert_eq!(host.bodies().len(), 3);
    assert!(host.undo_labels().is_empty());
}

#[test]
fn baumknoten_mit_tooltip() {
    let (_wache, mut host) = gestartet();
    assert!(host.tree().is_empty(), "ohne Zahnrad kein Knoten");
    let id = zahnrad(&mut host, 24.0);
    let baum = host.tree();
    assert_eq!(baum.len(), 1, "ein Knoten je Zahnrad");
    assert_eq!(baum[0].id, id.to_string());
    assert_eq!(baum[0].tooltip.as_deref(), Some("Module 2 mm, 24 teeth"));
    assert_eq!(baum[0].commands, vec!["gegenrad".to_string()]);
}

#[test]
fn baum_folgt_rueckgaengig_und_bearbeiten() {
    let (_wache, mut host) = gestartet();
    let id = zahnrad(&mut host, 24.0);
    host.run_command("gegenrad", mit_ziel(id)).unwrap();
    assert_eq!(host.tree().len(), 2);
    // Rückgängig nimmt Körper und Tabelle zusammen zurück.
    assert!(host.undo());
    assert_eq!(host.tree().len(), 1);
    assert_eq!(host.bodies().len(), 1);
    // Bearbeiten (Doppelklick) ersetzt den Körper: gleiche Kennung, neue Werte im Baum und im
    // nächsten Gegenrad (Abstand und Zähne folgen den neuen Werten).
    host.edit_body(id).unwrap();
    host.set_field("zahnrad", "zaehne", zahl(30.0)).unwrap();
    host.press_ok("zahnrad").unwrap();
    let baum = host.tree();
    assert_eq!(baum.len(), 1);
    assert_eq!(baum[0].id, id.to_string());
    assert_eq!(baum[0].tooltip.as_deref(), Some("Module 2 mm, 30 teeth"));
    host.run_command("gegenrad", mit_ziel(id)).unwrap();
    let koerper = host.bodies();
    assert!((mitte(&koerper[1]).0 - mitte(&koerper[0]).0 - 2.0 * (30.0 + 24.0) / 2.0).abs() < 1e-9);
    // Rückgängig nimmt erst das Gegenrad, dann die Bearbeitung zurück: Der Baum zeigt wieder 24.
    assert!(host.undo());
    assert!(host.undo());
    assert_eq!(host.bodies().len(), 1);
    let baum = host.tree();
    assert_eq!(baum.len(), 1);
    assert_eq!(baum[0].tooltip.as_deref(), Some("Module 2 mm, 24 teeth"));
}

/// Kommentarzeilen, die zusammen genau `n` Bytes lang sind (`n` ist 0 oder mindestens 2), und ihre
/// Zahl.
fn fuellen(n: usize) -> (String, usize) {
    let (mut s, mut zeilen, mut rest) = (String::new(), 0, n);
    while rest > 0 {
        let l = match rest {
            r if r > 4001 => 4000,
            r if r > 4000 => 3999, // kein Rest von 1
            r => r,
        };
        s.push('#');
        s.push_str(&"x".repeat(l - 2));
        s.push('\n');
        rest -= l;
        zeilen += 1;
    }
    (s, zeilen)
}

#[test]
fn zu_lange_zeile_an_jeder_stelle() {
    let (_wache, mut host) = gestartet();
    let stueck = 64 * 1024;
    // Die lange Zeile (5000 Zeichen, Kommentar) liegt am Anfang, mitten im Stück, über der
    // Stückgrenze, genau davor und genau dahinter.
    for n in [
        0,
        1000,
        stueck - 2500,
        stueck - 5002,
        stueck - 1,
        stueck,
        stueck + 7,
    ] {
        for ende in ["\n2;20;10;0;0\n", ""] {
            let (vorn, zeilen) = fuellen(n);
            let text = format!("{vorn}#{}{ende}", "y".repeat(5000));
            let e = csv::parse(&text).unwrap_err();
            assert_eq!(
                (e.zeile, e.art),
                (zeilen + 1, Art::ZuLang),
                "parse, n = {n}"
            );
            // Der Job in Stücken urteilt gleich.
            satz_waehlen(&mut host, &text);
            assert!(host.bodies().is_empty());
            let fehler = &host.status().unwrap().args[0].1;
            assert!(
                fehler.starts_with(&format!("Line {}:", zeilen + 1)),
                "Job, n = {n}: {fehler}"
            );
        }
    }
}

#[test]
fn modul_aus_einstellung() {
    let (_wache, mut host) = gestartet();
    host.set_setting("modul", "3");
    zahnrad(&mut host, 20.0);
    assert_eq!(
        host.bodies()[0].props.note.as_deref(),
        Some("20 teeth, module 3 mm")
    );
    assert_eq!(
        host.tree()[0].tooltip.as_deref(),
        Some("Module 3 mm, 20 teeth")
    );
    // Komma als Dezimalzeichen; Unsinn fällt auf die Vorgabe 2 zurück.
    host.set_setting("modul", "2,5");
    zahnrad(&mut host, 20.0);
    assert_eq!(
        host.bodies()[1].props.note.as_deref(),
        Some("20 teeth, module 2.5 mm")
    );
    host.set_setting("modul", "viel");
    zahnrad(&mut host, 20.0);
    assert_eq!(
        host.bodies()[2].props.note.as_deref(),
        Some("20 teeth, module 2 mm")
    );
}

/// Wählt über den Befehl „Zahnradsatz aus Liste“ die Datei mit `inhalt`.
fn satz_waehlen(host: &mut TestHost, inhalt: &str) {
    host.run_command("satz", ohne_ziel()).unwrap();
    host.answer_file(Some(inhalt.as_bytes().to_vec()));
}

#[test]
fn satz_aus_csv_ein_schritt() {
    let (_wache, mut host) = gestartet();
    satz_waehlen(&mut host, &liste(3));
    let koerper = host.bodies();
    assert_eq!(koerper.len(), 3);
    // Ein Schritt für alle drei.
    assert_eq!(host.undo_labels(), vec!["Insert gear set".to_string()]);
    let xs: Vec<f64> = koerper.iter().map(|k| mitte(k).0).collect();
    assert_eq!(xs, vec![0.0, 50.0, 100.0]);
    // Der Fortschritt endet bei 1; der Job ist zu Ende.
    assert_eq!(host.job_progress().last(), Some(&Some(1.0)));
    let (stufe, key) = status(&host);
    assert_eq!((stufe, key.as_str()), (StatusLevel::Success, "satz-fertig"));
    assert_eq!(
        host.status().unwrap().args,
        [("n".to_string(), "3".to_string())]
    );
    // Rückgängig nimmt alle drei auf einmal zurück.
    assert!(host.undo());
    assert!(host.bodies().is_empty());
    assert!(host.tree().is_empty());
}

#[test]
fn satz_aus_csv_in_stuecken() {
    let (_wache, mut host) = gestartet();
    // Gut 150 KiB: 1000 Zeilen, dazwischen lange Kommentarzeilen, manche Zeile liegt über einer
    // Stückgrenze (64 KiB).
    let mut text = String::from("# Zahnradsatz\n");
    for i in 0..300 {
        text.push_str(&format!("2;20;10;{};0\n# {}\n", i * 50, "x".repeat(450)));
    }
    assert!(text.len() > 3 * 64 * 1024 - 64 * 1024);
    satz_waehlen(&mut host, &text);
    assert_eq!(host.bodies().len(), 300);
    let fortschritt = host.job_progress();
    assert!(fortschritt.len() >= 3, "mehrere Stücke: {fortschritt:?}");
    assert!(fortschritt.windows(2).all(|w| w[0] <= w[1]), "wächst");
    assert_eq!(fortschritt.last(), Some(&Some(1.0)));
}

#[test]
fn satz_abbrechen_hinterlaesst_nichts() {
    let (_wache, mut host) = gestartet();
    // Über 64 KiB, also mindestens zwei Stücke; die Zeilen sind in Ordnung.
    let mut text = String::new();
    for i in 0..200 {
        text.push_str(&format!("2;20;10;{};0\n# {}\n", i * 50, "x".repeat(500)));
    }
    assert!(text.len() > 64 * 1024);
    // Das erste Stück wird gelesen, vor dem zweiten sieht der Job den Abbruch.
    host.cancel_job_after(1);
    satz_waehlen(&mut host, &text);
    assert!(host.bodies().is_empty());
    assert!(host.undo_labels().is_empty());
    assert_eq!(
        status(&host),
        (StatusLevel::Info, "satz-abgebrochen".into())
    );
    assert_eq!(host.job_progress().len(), 1, "nur das erste Stück");
}

#[test]
fn satz_fehlerhafte_zeile() {
    let (_wache, mut host) = gestartet();
    satz_waehlen(&mut host, "2;20;10;0;0\na;b\n2;20;10;50;0\n");
    assert!(host.bodies().is_empty());
    assert!(host.undo_labels().is_empty());
    let (stufe, key) = status(&host);
    assert_eq!((stufe, key.as_str()), (StatusLevel::Error, "satz-fehler"));
    let fehler = &host.status().unwrap().args[0].1;
    assert!(fehler.starts_with("Line 2:"), "{fehler}");
}

#[test]
fn satz_fehler_bei_ungueltigem_wert() {
    let (_wache, mut host) = gestartet();
    // 5 Zähne sind zu wenig; die Zeilennummer zählt die Kopfzeile mit.
    satz_waehlen(
        &mut host,
        "modul;zaehne;dicke;x;y\n2;20;10;0;0\n2;5;10;50;0\n",
    );
    assert!(host.bodies().is_empty());
    let fehler = &host.status().unwrap().args[0].1;
    assert!(fehler.starts_with("Line 3:"), "{fehler}");
    assert!(fehler.contains("6 to 200"), "{fehler}");
}

#[test]
fn satz_hoechstens_1000_raeder() {
    let (_wache, mut host) = gestartet();
    satz_waehlen(&mut host, &liste(1000));
    assert_eq!(host.bodies().len(), 1000);
    assert_eq!(host.undo_labels().len(), 1);
    // Eins mehr: nichts wird eingesetzt, die Meldung nennt die Zeile.
    assert!(host.undo());
    satz_waehlen(&mut host, &liste(1001));
    assert!(host.bodies().is_empty());
    let fehler = &host.status().unwrap().args[0].1;
    assert!(fehler.starts_with("Line 1002:"), "{fehler}");
}

#[test]
fn satz_ohne_datei_oder_leer() {
    let (_wache, mut host) = gestartet();
    // „Abbrechen“ im Datei-Dialog: nichts geschieht.
    host.run_command("satz", ohne_ziel()).unwrap();
    host.answer_file(None);
    assert!(host.bodies().is_empty());
    assert!(host.status().is_none());
    // Eine Liste ohne Zahnräder.
    satz_waehlen(&mut host, "modul;zaehne;dicke;x;y\n");
    assert_eq!(status(&host), (StatusLevel::Warning, "satz-leer".into()));
    assert!(host.undo_labels().is_empty());
}

#[test]
fn csv_komma_und_kopfzeile() {
    // Kopfzeile, Komma als Trenner.
    let r = csv::parse("modul,zaehne,dicke,x,y\n2,20,10,0,0\n1.5,12,4,10.5,-3\n").unwrap();
    assert_eq!(r.len(), 2);
    assert_eq!((r[1].modul, r[1].zaehne, r[1].dicke), (1.5, 12, 4.0));
    assert_eq!((r[1].x, r[1].y), (10.5, -3.0));
    // Semikolon mit Dezimalkomma, ohne Kopfzeile, Windows-Zeilenenden, ohne Umbruch am Ende.
    let r = csv::parse("2,5;20;10;0,5;0\r\n3;18;8;60;0").unwrap();
    assert_eq!(r[0].modul, 2.5);
    assert_eq!(r[0].x, 0.5);
    assert_eq!(r[1].zaehne, 18);
    // Leere Zeilen und Kommentare werden übersprungen, die Marke der Byte-Reihenfolge ebenso.
    let r = csv::parse("\u{feff}modul;zaehne;dicke;x;y\n\n# Kommentar\n2;20;10;0;0\n").unwrap();
    assert_eq!(r.len(), 1);
    // Eine Kopfzeile gibt es nur am Anfang.
    let e = csv::parse("2;20;10;0;0\nmodul;zaehne;dicke;x;y\n").unwrap_err();
    assert_eq!((e.zeile, e.art), (2, Art::Zahl(1)));
    // Falsche Spaltenzahl, Zähne außerhalb der Grenzen, zu viele Zeilen.
    let e = csv::parse(
        "2;20;10
",
    )
    .unwrap_err();
    assert_eq!((e.zeile, e.art), (1, Art::Spalten(3)));
    let e = csv::parse(
        "2;20;10;0;0
2;5;10;0;0
",
    )
    .unwrap_err();
    assert_eq!((e.zeile, e.art), (2, Art::Wert("fehler-zaehne")));
    let e = csv::parse(&liste(1001)).unwrap_err();
    assert_eq!((e.zeile, e.art), (1002, Art::ZuViele));
    assert_eq!(csv::parse(&liste(1000)).unwrap().len(), 1000);
}

#[test]
fn kopfzeile_nur_ohne_zahl() {
    // Eine kaputte erste Zeile (zweite Spalte ist eine Zahl) ist keine Kopfzeile.
    let e = csv::parse("x;20;10;0;0\n2;20;10;0;0\n").unwrap_err();
    assert_eq!((e.zeile, e.art), (1, Art::Zahl(1)));
    assert_eq!(csv::parse("a;b;c;d;e\n2;20;10;0;0\n").unwrap().len(), 1);
}
