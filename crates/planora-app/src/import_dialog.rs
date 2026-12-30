//! Fenster „Netz importieren“ (Spec §8): Datei wählen (STL, OBJ), im Arbeitsthread lesen
//! (Fortschritt, Abbrechen), Prüfbericht, Name und Einheit der Datei, „Importieren“. Das
//! Dokument ändert sich erst beim Importieren und nur bei Erfolg (Spec §5). Ein gelesenes Netz
//! gehört zu dem Dokumentstand, bei dem die Datei gewählt wurde; hat sich das Dokument seither
//! geändert, wird nichts übernommen.

use crate::browser::error_color;
use crate::cards::card_row;
use crate::dialog::{Dialog, DialogSize};
use crate::export_dialog::{PROGRESS_WIDTH, REPAINT, file_name, group_digits};
use crate::file_chooser::{ChooserAction, FileChooser};
use crate::jobs::{Job, Poll};
use crate::mesh_body::{report_text, warning_color};
use crate::msg::Msg;
use crate::places::Places;
use crate::state::AppState;
use crate::theme;
use planora_exchange::{ExchangeError, ExchangeMesh, MeshReport, check_mesh, import_file};
use planora_feature::FeatureId;
use planora_i18n::tr;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Hinweis bei nicht geschlossenem Netz.
pub fn open_mesh_hint() -> String {
    tr!("meshimport-open-hint")
}
/// Meldung, wenn sich das Dokument seit der Dateiwahl geändert hat.
pub fn stale() -> Msg {
    crate::msg!("import-stale")
}
/// Meldung, wenn ein Arbeitsthread ohne Ergebnis endet.
pub fn lost() -> Msg {
    crate::msg!("import-lost")
}

/// Einheit der Quelldatei (Spec §8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Millimeter,
    Zentimeter,
    Meter,
    Zoll,
}

impl Unit {
    pub const ALL: [Unit; 4] = [Unit::Millimeter, Unit::Zentimeter, Unit::Meter, Unit::Zoll];

    /// Millimeter je Einheit der Datei (Maßstab des Netz-Körpers).
    pub fn factor(self) -> f64 {
        match self {
            Unit::Millimeter => 1.0,
            Unit::Zentimeter => 10.0,
            Unit::Meter => 1000.0,
            Unit::Zoll => 25.4,
        }
    }

    pub fn label(self) -> String {
        match self {
            Unit::Millimeter => tr!("import-unit-mm"),
            Unit::Zentimeter => tr!("import-unit-cm"),
            Unit::Meter => tr!("import-unit-m"),
            Unit::Zoll => tr!("import-unit-inch"),
        }
    }
}

/// Gelesene und geprüfte Datei.
pub struct Loaded {
    pub path: PathBuf,
    pub mesh: Arc<ExchangeMesh>,
    pub report: MeshReport,
    /// Änderungszähler des Dokuments bei der Dateiwahl; `None`, wenn das Lesen ohne Dokument
    /// angestoßen wurde (dann entfällt der Vergleich).
    pub edits: Option<u64>,
}

type ReadJob = Job<Result<(ExchangeMesh, MeshReport), ExchangeError>>;

/// Laufendes Lesen: Datei, Dokumentstand bei der Dateiwahl, Auftrag.
struct Reading {
    path: PathBuf,
    edits: Option<u64>,
    job: ReadJob,
}

pub struct ImportDialog {
    chooser: FileChooser,
    /// Markierung der Dateiauswahl (Ordner, Name) beim Anstoßen des Lesens. Weicht sie davon
    /// ab, gehört die Prüfung nicht mehr zur Markierung und wird verworfen.
    mark: (PathBuf, String),
    reading: Option<Reading>,
    pub loaded: Option<Loaded>,
    pub name: String,
    pub unit: Unit,
    /// Meldung im Fenster; wird beim Zeichnen übersetzt.
    pub error: Option<Msg>,
    /// Rechteck des Fensters im letzten Bild (Tests der vollen Breite).
    pub last_rect: Option<egui::Rect>,
    /// Rechtecke der Karten im letzten Bild (Tests der gleichen Höhe).
    pub last_cards: Vec<egui::Rect>,
}

/// Dateiname ohne Endung als Vorschlag für den Namen.
fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().trim().to_string())
        .unwrap_or_default()
}

impl ImportDialog {
    pub fn new(dir: PathBuf) -> ImportDialog {
        ImportDialog {
            chooser: FileChooser::open(dir, vec!["stl", "obj"]),
            mark: (PathBuf::new(), String::new()),
            reading: None,
            loaded: None,
            name: String::new(),
            unit: Unit::Millimeter,
            error: None,
            last_rect: None,
            last_cards: Vec::new(),
        }
    }

    /// Liest `path` im Arbeitsthread und prüft das Netz (ohne Bindung an ein Dokument).
    pub fn load(&mut self, path: PathBuf) {
        self.start(path, None);
    }

    /// Wie [`ImportDialog::load`], das Ergebnis gilt aber nur für den Dokumentstand `edits`.
    pub fn load_at(&mut self, path: PathBuf, edits: u64) {
        self.start(path, Some(edits));
    }

    fn start(&mut self, path: PathBuf, edits: Option<u64>) {
        self.error = None;
        self.loaded = None;
        self.mark = self.current_mark();
        let source = path.clone();
        // Ein noch laufendes Lesen wird hier fallengelassen und damit abgebrochen.
        self.reading = Some(Reading {
            path,
            edits,
            job: Job::spawn(move |progress| {
                let mesh = import_file(&source, progress)?;
                let report = check_mesh(&mesh);
                Ok((mesh, report))
            }),
        });
    }

    /// Die Meldung im Fenster in der aktuellen Sprache.
    pub fn error_text(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    pub fn is_loading(&self) -> bool {
        self.reading.is_some()
    }

    pub fn progress(&self) -> f32 {
        self.reading.as_ref().map_or(0.0, |r| r.job.fraction())
    }

    /// Bricht das Lesen ab (der Arbeitsthread endet beim nächsten Prüfen).
    pub fn cancel(&mut self) {
        if self.reading.take().is_some() {
            self.error = Some(crate::msg!("projects-cancelled"));
        }
    }

    /// Holt das Ergebnis des Lesens ab; mit `block` wird gewartet (Tests).
    pub fn tick(&mut self, block: bool) {
        let done = match &self.reading {
            Some(r) => match r.job.fetch(block) {
                Poll::Pending => None,
                Poll::Ready(res) => Some(res.map_err(|e: ExchangeError| Msg::Raw(e.to_string()))),
                Poll::Lost => Some(Err(lost())),
            },
            None => None,
        };
        let Some(result) = done else { return };
        // Nach `Ready` oder `Lost` liefert der Auftrag nichts mehr: verwerfen.
        let Some(Reading { path, edits, .. }) = self.reading.take() else {
            return;
        };
        match result {
            Ok((mesh, report)) => {
                self.name = file_stem(&path);
                self.loaded = Some(Loaded {
                    path,
                    mesh: Arc::new(mesh),
                    report,
                    edits,
                });
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Ordner und markierter Name der Dateiauswahl.
    fn current_mark(&self) -> (PathBuf, String) {
        (
            self.chooser.dir().to_path_buf(),
            self.chooser.file_name.clone(),
        )
    }

    /// Wie Fusion liest erst „Öffnen“ (oder ein Doppelklick); ein Klick markiert nur. Ist
    /// seit dem Lesen etwas anderes markiert, wird die Prüfung verworfen (samt Name, Einheit
    /// und „Importieren“), auch wenn danach wieder dieselbe Datei markiert wird: Ein veralteter
    /// Prüfstand steht nie neben einer anderen Markierung.
    fn drop_if_unmarked(&mut self) {
        if (self.loaded.is_some() || self.reading.is_some()) && self.current_mark() != self.mark {
            self.loaded = None;
            self.reading = None;
        }
    }

    /// Ist das gelesene Netz noch zum Dokument passend? Sonst wird es verworfen.
    fn drop_if_stale(&mut self, state: &AppState) {
        if let Some(l) = &self.loaded
            && l.edits.is_some_and(|e| e != state.document.edit_count())
        {
            self.loaded = None;
            self.error = Some(stale());
        }
    }

    /// Legt den Netz-Körper an (Name, Einheit); das Dokument ändert sich nur bei Erfolg.
    pub fn import(&self, state: &mut AppState) -> Result<FeatureId, String> {
        self.import_msg(state).map_err(|m| m.text())
    }

    /// Wie [`ImportDialog::import`], der Fehler ist aber der Grund (das Fenster behält ihn).
    fn import_msg(&self, state: &mut AppState) -> Result<FeatureId, Msg> {
        let Some(l) = &self.loaded else {
            return Err(crate::msg!("import-choose-file"));
        };
        if l.edits.is_some_and(|e| e != state.document.edit_count()) {
            return Err(stale());
        }
        state
            .import_mesh(&self.name, Arc::clone(&l.mesh), self.unit.factor())
            .map_err(Msg::Raw)
    }

    /// Zeichnet das Fenster; `true`, solange es offen bleiben soll.
    ///
    /// `places` sind die gemeinsamen Schnellzugriffe der Dateiauswahl (Favoriten,
    /// Projektordner); geänderte Favoriten stehen danach darin.
    pub fn show_in(
        &mut self,
        ctx: &egui::Context,
        state: &mut AppState,
        last_dir: &mut Option<PathBuf>,
        places: &mut Places,
    ) -> bool {
        self.tick(false);
        self.drop_if_stale(state);
        self.drop_if_unmarked();
        let (mut open, mut close, mut cancel, mut import) = (true, false, false, false);
        let name_enter = std::cell::Cell::new(false);
        let mut chosen = None;
        let mut cards = Vec::new();
        let (mut name, mut unit) = (self.name.clone(), self.unit);
        let loading = self.is_loading().then(|| self.progress());
        let has_loaded = self.loaded.is_some();
        let error = self.error_text();
        // Die Dateiauswahl zeichnet oben (rollt) und in der Fußzeile (Öffnen, Abbrechen).
        let chooser = RefCell::new(&mut self.chooser);
        let (mut body_action, mut footer_action) = (ChooserAction::None, ChooserAction::None);
        let response = Dialog::new(tr!("meshimport-title"), DialogSize::File)
            .dock_key("mesh_import")
            .center_on_open()
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    // Esc wie „Abbrechen“: beim Lesen endet das Lesen, sonst schließt das Fenster.
                    if crate::window_escape::pressed(ui) {
                        if loading.is_some() {
                            cancel = true;
                        } else {
                            close = true;
                        }
                    }
                    ui.strong(tr!("meshimport-choose"));
                    body_action = chooser.borrow_mut().show_body(ui, places);
                    if let Some(f) = loading {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::ProgressBar::new(f)
                                    .desired_width(PROGRESS_WIDTH)
                                    .text(tr!("import-reading")),
                            );
                            if ui.button(tr!("common-cancel")).clicked() {
                                cancel = true;
                            }
                        });
                    }
                    if let Some(e) = &error {
                        ui.colored_label(error_color(ui.visuals().dark_mode), e);
                    }
                    if let Some(l) = &self.loaded {
                        ui.separator();
                        let mut report_card = |ui: &mut egui::Ui| {
                            ui.strong(tr!("meshimport-check"));
                            ui.label(tr!("meshimport-file", name = file_name(&l.path)));
                            ui.label(tr!(
                                "meshimport-counts",
                                triangles = group_digits(l.report.triangles as u64),
                                points = group_digits(l.report.vertices as u64)
                            ));
                            if l.report.closed {
                                ui.label(report_text(&l.report));
                            } else {
                                ui.colored_label(
                                    warning_color(ui.visuals().dark_mode),
                                    report_text(&l.report),
                                );
                                ui.colored_label(
                                    warning_color(ui.visuals().dark_mode),
                                    open_mesh_hint(),
                                );
                            }
                        };
                        let mut name_card = |ui: &mut egui::Ui| {
                            ui.strong(tr!("props-name"));
                            let r = theme::text_field(
                                ui,
                                egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY),
                            );
                            // Wie Fusion: Enter im Namen übernimmt (die Dateiauswahl hat ihr
                            // eigenes Enter, darum nur aus dem Feld).
                            if crate::dialog::left_with_enter(ui, &r) {
                                name_enter.set(true);
                            }
                            ui.add_space(4.0);
                            ui.strong(tr!("import-unit-title"));
                            ui.horizontal_wrapped(|ui| {
                                for u in Unit::ALL {
                                    ui.radio_value(&mut unit, u, u.label());
                                }
                            });
                        };
                        let row: &mut [&mut dyn FnMut(&mut egui::Ui)] =
                            &mut [&mut report_card, &mut name_card];
                        cards = card_row(ui, "import", row);
                    }
                },
                |ui| {
                    // Fußzeile: bleibt stehen, auch wenn der Inhalt darüber rollt. Die Dateiauswahl
                    // ist immer zu sehen, darum kein eigenes „Schließen“: „Abbrechen“ schließt.
                    footer_action = chooser.borrow_mut().show_footer(ui);
                    if has_loaded && (ui.button(tr!("import-import")).clicked() || name_enter.get())
                    {
                        import = true;
                    }
                },
            );
        for action in [body_action, footer_action] {
            match action {
                ChooserAction::Chosen(p) => chosen = Some(p),
                ChooserAction::Cancel => close = true,
                ChooserAction::None => {}
            }
        }
        self.last_rect = response.map(|r| r.response.rect);
        self.last_cards = cards;
        (self.name, self.unit) = (name, unit);
        if loading.is_some() {
            ctx.request_repaint_after(REPAINT);
        }
        if cancel {
            self.cancel();
        }
        if let Some(p) = chosen {
            *last_dir = p.parent().map(Path::to_path_buf);
            self.load_at(p, state.document.edit_count());
        }
        if import {
            match self.import_msg(state) {
                Ok(_) => return false,
                Err(e) => self.error = Some(e),
            }
        }
        open && !close
    }
}
