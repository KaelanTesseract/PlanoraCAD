//! Fenster „Netz importieren“: lesen im Arbeitsthread, Bericht, Name, Einheit, Abbrechen,
//! Fehler, volle Breite (Teilprojekt 9, Task 17).

use planora_app::export_dialog::{ExportDialog, ExportStatus};
use planora_app::fonts;
use planora_app::import_dialog::*;
use planora_app::state::*;
use planora_app::testing::collect_texts;
use planora_exchange::{ExchangeMesh, ExportBody, Format, export_file};
use std::fs;
use std::path::{Path, PathBuf};

/// Einheitswürfel, Dreiecke von außen gegen den Uhrzeigersinn.
fn cube() -> ExchangeMesh {
    ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ],
        indices: vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7,
            3, 1, 2, 6, 1, 6, 5,
        ],
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("planora-import-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// Schreibt `mesh` als STL nach `dir/name`.
fn write_stl(dir: &Path, name: &str, mesh: ExchangeMesh) -> PathBuf {
    let path = dir.join(name);
    export_file(
        &path,
        Format::Stl,
        &[ExportBody {
            name: "x".into(),
            mesh,
        }],
    )
    .unwrap();
    path
}

fn wide() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1200.0, 800.0),
        )),
        ..Default::default()
    }
}

fn draw(d: &mut ImportDialog, s: &mut AppState) -> String {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    let mut dir = None;
    let mut text = String::new();
    for _ in 0..3 {
        let out = ctx.run_ui(wide(), |ui| {
            assert!(d.show_in(
                ui.ctx(),
                s,
                &mut dir,
                &mut planora_app::places::Places::default()
            ));
        });
        text = collect_texts(&out);
        out.drop_without_applying_deltas();
    }
    text
}

#[test]
fn a_file_is_read_checked_and_imported_with_its_unit() {
    let dir = temp_dir("einheit");
    let path = write_stl(&dir, "Würfel.stl", cube());
    let mut s = AppState::new();
    let mut d = ImportDialog::new(dir.clone());
    d.load(path);
    d.tick(true);
    let l = d.loaded.as_ref().unwrap();
    assert_eq!(l.report.triangles, 12);
    assert!(l.report.closed);
    assert_eq!(d.name, "Würfel");
    assert_eq!(d.unit, Unit::Millimeter, "Vorgabe Millimeter");
    d.unit = Unit::Zoll;
    d.import(&mut s).unwrap();
    assert!((s.bodies[0].mass.volume - 25.4f64.powi(3)).abs() < 1e-6);
    let factors: Vec<f64> = Unit::ALL.iter().map(|u| u.factor()).collect();
    assert_eq!(factors, [1.0, 10.0, 1000.0, 25.4]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn broken_files_show_a_named_error_and_change_nothing() {
    let dir = temp_dir("kaputt");
    let p = dir.join("kaputt.obj");
    fs::write(&p, "v 0 0 0\nf 1 2 3\n").unwrap();
    let mut s = AppState::new();
    let mut d = ImportDialog::new(dir.clone());
    d.load(p);
    d.tick(true);
    assert!(d.loaded.is_none());
    assert_eq!(
        d.error_text().as_deref(),
        Some("Zeile 2: Die Fläche verweist auf einen Punkt, den es nicht gibt")
    );
    assert!(d.import(&mut s).is_err());
    assert!(s.document.features().is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cancelling_drops_the_reading() {
    let dir = temp_dir("abbrechen");
    let path = write_stl(&dir, "w.stl", cube());
    let mut d = ImportDialog::new(dir.clone());
    d.load(path);
    assert!(d.is_loading());
    d.cancel();
    assert!(!d.is_loading());
    assert!(d.loaded.is_none());
    assert_eq!(d.error_text().as_deref(), Some("Abgebrochen"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_open_mesh_is_imported_with_a_warning() {
    let dir = temp_dir("offen");
    let mut open = cube();
    open.indices.truncate(33);
    let path = write_stl(&dir, "offen.stl", open);
    let mut s = AppState::new();
    let mut d = ImportDialog::new(dir.clone());
    d.load(path);
    d.tick(true);
    assert!(!d.loaded.as_ref().unwrap().report.closed);
    let text = draw(&mut d, &mut s);
    assert!(text.contains(&open_mesh_hint()), "{text}");
    d.import(&mut s).unwrap();
    assert_eq!(s.bodies[0].kind, BodyKind::Mesh);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_window_is_centred_720_wide_with_equal_cards_and_plain_texts() {
    let dir = temp_dir("fenster");
    let path = write_stl(&dir, "Teil.stl", cube());
    let mut s = AppState::new();
    let mut d = ImportDialog::new(dir.clone());
    let text = draw(&mut d, &mut s);
    assert!(
        text.contains("STL oder OBJ") && text.contains("Teil.stl"),
        "{text}"
    );
    d.load(path);
    d.tick(true);
    let text = draw(&mut d, &mut s);
    let rect = d.last_rect.unwrap();
    assert!(
        (rect.width() - 720.0).abs() <= 1.0 && (rect.center().x - 600.0).abs() <= 1.0,
        "720 breit und mittig: {rect:?}"
    );
    assert_eq!(d.last_cards.len(), 2);
    assert!((d.last_cards[0].height() - d.last_cards[1].height()).abs() < 0.5);
    for word in [
        "Netz importieren",
        "Prüfung",
        "12 Dreiecke",
        "Das Netz ist geschlossen.",
        "Name",
        "Einheit der Datei",
        "Millimeter",
        "Zentimeter",
        "Meter",
        "Zoll",
        "Importieren",
    ] {
        assert!(text.contains(word), "„{word}“ fehlt:\n{text}");
    }
    assert!(s.document.features().is_empty(), "Zeichnen ändert nichts");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_imported_mesh_body_can_be_exported_again() {
    let dir = temp_dir("wieder");
    let path = write_stl(&dir, "w.stl", cube());
    let mut s = AppState::new();
    let mut d = ImportDialog::new(dir.clone());
    d.load(path);
    d.tick(true);
    d.import(&mut s).unwrap();
    let mut e = ExportDialog::new(&s);
    e.tick(&s, true);
    assert!(matches!(
        e.status(&s),
        ExportStatus::Ready { triangles: 12, .. }
    ));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_result_for_an_older_document_is_never_imported() {
    let dir = temp_dir("veraltet");
    let path = write_stl(&dir, "w.stl", cube());
    let mut s = AppState::new();
    let mut d = ImportDialog::new(dir.clone());
    d.load_at(path, s.document.edit_count());
    d.tick(true);
    let mesh = std::sync::Arc::clone(&d.loaded.as_ref().unwrap().mesh);
    // Das Dokument ändert sich, bevor „Importieren“ gedrückt wird.
    s.import_mesh("Anderes", mesh, 1.0).unwrap();
    let before = s.document.features().len();
    assert_eq!(d.import(&mut s), Err(stale().text()));
    assert_eq!(s.document.features().len(), before, "nichts ändert sich");
    // Beim Zeichnen wird das veraltete Ergebnis verworfen und die Meldung gezeigt.
    let text = draw(&mut d, &mut s);
    assert!(d.loaded.is_none());
    assert_eq!(d.error, Some(stale()));
    assert!(text.contains(&stale().text()), "{text}");
    assert_eq!(s.document.features().len(), before);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn choosing_another_file_replaces_the_pending_reading() {
    let dir = temp_dir("zweite");
    let first = write_stl(&dir, "eins.stl", cube());
    let mut open = cube();
    open.indices.truncate(33);
    let second = write_stl(&dir, "zwei.stl", open);
    let mut d = ImportDialog::new(dir.clone());
    d.load(first);
    d.load(second);
    d.tick(true);
    let l = d.loaded.as_ref().unwrap();
    assert_eq!(d.name, "zwei");
    assert!(!l.report.closed, "es zählt nur die zuletzt gewählte Datei");
    // Nach dem Abholen gibt es keinen Auftrag mehr, ein weiteres tick ändert nichts.
    d.tick(true);
    assert!(d.loaded.is_some() && d.error.is_none());
    let _ = fs::remove_dir_all(&dir);
}

fn tr(id: &str) -> String {
    planora_i18n::t(id)
}

/// Ein gezeichneter Text mit Rechteck.
struct Seen {
    text: String,
    rect: egui::Rect,
}

fn walk(shape: &egui::epaint::Shape, out: &mut Vec<Seen>) {
    match shape {
        egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
        egui::epaint::Shape::Text(t) => out.push(Seen {
            text: t.galley.text().to_string(),
            rect: egui::Rect::from_min_size(t.pos, t.galley.size()),
        }),
        _ => {}
    }
}

/// Fenster ohne Bildschirm, ein Kontext über alle Bilder (Klicks und Doppelklicks zählen
/// wie in der App).
struct Rig {
    ctx: egui::Context,
    dir: Option<PathBuf>,
    places: planora_app::places::Places,
}

impl Rig {
    fn new() -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        Rig {
            ctx,
            dir: None,
            places: planora_app::places::Places {
                drives: Some(vec![]),
                ..Default::default()
            },
        }
    }

    fn frame(
        &mut self,
        d: &mut ImportDialog,
        s: &mut AppState,
        events: Vec<egui::Event>,
    ) -> Vec<Seen> {
        self.run(d, s, events, 0.05)
    }

    /// Ein Bild `dt` Sekunden nach dem vorigen.
    fn run(
        &mut self,
        d: &mut ImportDialog,
        s: &mut AppState,
        events: Vec<egui::Event>,
        dt: f64,
    ) -> Vec<Seen> {
        let time = self.ctx.input(|i| i.time) + dt;
        let raw = egui::RawInput {
            events,
            time: Some(time),
            ..wide()
        };
        let (dir, places) = (&mut self.dir, &mut self.places);
        let out = self.ctx.run_ui(raw, |ui| {
            assert!(d.show_in(ui.ctx(), s, dir, places));
        });
        let mut seen = Vec::new();
        for c in &out.shapes {
            walk(&c.shape, &mut seen);
        }
        out.drop_without_applying_deltas();
        seen
    }

    fn settle(&mut self, d: &mut ImportDialog, s: &mut AppState) -> Vec<Seen> {
        let mut seen = Vec::new();
        for _ in 0..3 {
            seen = self.frame(d, s, vec![]);
        }
        seen
    }

    /// `n` Klicks auf den Text `text` (2 = Doppelklick); davor eine Pause, damit frühere
    /// Klicks nicht mitzählen.
    fn clicks(&mut self, d: &mut ImportDialog, s: &mut AppState, text: &str, n: usize) {
        let seen = self.settle(d, s);
        let at = seen
            .iter()
            .find(|v| v.text == text)
            .unwrap_or_else(|| panic!("„{text}“ not drawn"))
            .rect
            .center();
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.run(d, s, vec![egui::Event::PointerMoved(at)], 1.0);
        for _ in 0..n {
            self.frame(d, s, vec![button(true)]);
            self.frame(d, s, vec![button(false)]);
        }
        self.settle(d, s);
    }
}

#[test]
fn choosing_the_same_file_again_rechecks_it() {
    let dir = temp_dir("nochmal");
    let mut s = AppState::new();
    let mut open = cube();
    open.indices.truncate(33);
    // Doppelklick auf den Eintrag und Einfachklick mit „Öffnen“.
    for twice in [true, false] {
        write_stl(&dir, "teil.stl", cube());
        let mut d = ImportDialog::new(dir.clone());
        let mut rig = Rig::new();
        let choose = |rig: &mut Rig, d: &mut ImportDialog, s: &mut AppState| {
            if twice {
                rig.clicks(d, s, "teil.stl", 2);
            } else {
                rig.clicks(d, s, "teil.stl", 1);
                rig.clicks(d, s, &tr("chooser-open"), 1);
            }
            d.tick(true);
            rig.settle(d, s);
        };
        choose(&mut rig, &mut d, &mut s);
        assert!(d.loaded.as_ref().expect("read").report.closed);
        write_stl(&dir, "teil.stl", open.clone());
        choose(&mut rig, &mut d, &mut s);
        let l = d.loaded.as_ref().expect("read again");
        assert!(!l.report.closed, "the check shows the new file state");
    }
    let _ = fs::remove_dir_all(&dir);
}

/// Sind Prüfkarte und „Importieren“ gezeichnet?
fn shows_check(seen: &[Seen]) -> bool {
    let (check, import) = (tr("meshimport-check"), tr("import-import"));
    let has = |t: &str| seen.iter().any(|v| v.text == t);
    assert_eq!(has(&check), has(&import), "card and button go together");
    has(&check)
}

#[test]
fn a_check_is_hidden_once_another_file_is_marked() {
    let dir = temp_dir("markiert");
    let mut s = AppState::new();
    write_stl(&dir, "teil.stl", cube());
    write_stl(&dir, "anders.stl", cube());
    let mut d = ImportDialog::new(dir.clone());
    let mut rig = Rig::new();
    rig.clicks(&mut d, &mut s, "teil.stl", 2);
    d.tick(true);
    assert!(
        shows_check(&rig.settle(&mut d, &mut s)),
        "opened file is checked"
    );
    let mut open = cube();
    open.indices.truncate(33);
    write_stl(&dir, "teil.stl", open);
    // Nur markieren liest nicht: die Prüfung der anderen Datei verschwindet.
    rig.clicks(&mut d, &mut s, "anders.stl", 1);
    assert!(
        !shows_check(&rig.settle(&mut d, &mut s)),
        "no check next to another marked file"
    );
    // Wieder die gelesene Datei markiert: der alte Stand kommt nicht zurück.
    rig.clicks(&mut d, &mut s, "teil.stl", 1);
    assert!(!shows_check(&rig.settle(&mut d, &mut s)), "no stale check");
    rig.clicks(&mut d, &mut s, "teil.stl", 2);
    d.tick(true);
    assert!(shows_check(&rig.settle(&mut d, &mut s)), "opened again");
    assert!(!d.loaded.as_ref().expect("read again").report.closed);
    let _ = fs::remove_dir_all(&dir);
}
