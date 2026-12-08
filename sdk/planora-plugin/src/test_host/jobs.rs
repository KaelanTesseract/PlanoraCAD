//! Hintergrund-Aufgaben im Test-Host (`job.*`, `job-ctx.*`).
//!
//! Ein Job läuft synchron **nach** dem Aufruf, der ihn startete: in einer frischen Instanz des
//! Plug-ins (ohne `init`) `run-job`, danach `on-job` an die Hauptinstanz (schreibend). Hat das
//! Plug-in einen langen Schritt offen, wartet der Job wie im Programm, bis der Schritt endet.
//! Abgebrochen (`job.cancel` vor dem Lauf, [`TestHost::cancel_job_after`]) ist `cancelled`;
//! ein `done` wird bei `watch` zu `stale`, wenn sich Dokument oder Abschnitt seit dem Start
//! änderten.
//!
//! Im Job gilt, was das Programm erlaubt: Protokoll, Texte, der eigene Datenordner, Dateigriffe
//! lesen und `job-ctx`. Aufrufe mit Ergebnis sind sonst `not-in-job`, Aufrufe ohne Ergebnis tun
//! nichts und stehen im Protokoll (`… im Job <id>: not-in-job`).

use super::calls::Calls;
use super::texte::t;
use super::{SCHREIBEN, TestHost, Zustand, grenze_usize, kennung, max_befehlstext};
use crate::Result;
use crate::draw;
use crate::types::{
    Area, BodyInfo, BodyProps, BodyRecipe, CompoundRecipe, Dialog, DocState, FileFilter, FileMode,
    JobId, JobOutcome, LayerInfo, Level, Profile, RequestId, Right, Section, SketchInfo, Status,
    Watch,
};

/// Ein gestarteter Job, der noch nicht lief.
pub(crate) struct Job {
    id: JobId,
    kind: String,
    input: Vec<u8>,
    watch: Watch,
    /// Der Stand des Dokuments beim Start (für `stale`).
    start: Option<DocState>,
    /// `job.cancel` vor dem Lauf.
    abgebrochen: bool,
    /// [`TestHost::cancel_job_after`] beim Start.
    abbruch_nach: Option<u32>,
}

/// Ein gelaufener Job, dessen `on-job` noch aussteht.
pub(crate) struct FertigerJob {
    id: JobId,
    watch: Watch,
    start: Option<DocState>,
    ausgang: JobOutcome,
}

/// Der laufende Job (während `run-job`).
pub(crate) struct JobLauf {
    pub(crate) id: JobId,
    abfragen: u32,
    abbruch_nach: Option<u32>,
    /// Das Abbruch-Merkmal ist gesetzt.
    pub(crate) abgebrochen: bool,
}

/// Der Anteil auf [0, 1] begrenzt; `NaN` ist unbestimmt.
fn anteil(fraction: Option<f32>) -> Option<f32> {
    fraction.filter(|f| !f.is_nan()).map(|f| f.clamp(0.0, 1.0))
}

fn nicht_im_job<T>() -> Result<T> {
    Err(kennung("not-in-job").to_string())
}

impl Zustand {
    /// `job.start` außerhalb eines Jobs, in der Reihenfolge der Prüfungen des Programms: Wie
    /// dessen rohe Bindung erst Art, Eingabe und Text (vor dem Kopieren), dann „darf nur lesen“,
    /// Dokument und Platz (Test `job_start_pruefreihenfolge_wie_programm`).
    pub(crate) fn job_starten(
        &mut self,
        kind: &str,
        input: &[u8],
        label_key: &str,
        label_args: &[(String, String)],
        watch: Watch,
    ) -> Result<JobId> {
        // Vor dem Kopieren: Art und Eingabe.
        if kind.len() > max_befehlstext() {
            let max = max_befehlstext().to_string();
            return Err(t("befehlstext-lang", &[("max", &max)]));
        }
        let max_bytes = grenze_usize("max-bytes");
        if input.len() > max_bytes {
            return Err(t("zu-gross", &[("max", &max_bytes.to_string())]));
        }
        if label_key.len() > max_befehlstext() {
            let max = max_befehlstext().to_string();
            return Err(t("befehlstext-lang", &[("max", &max)]));
        }
        // Nur aus schreibenden Aufrufen; `init` gehört im Programm nicht dazu.
        if self.aufruf.is_some_and(|a| a.lesen) || !self.dienste {
            return Err(t("nur-lesen", &[]));
        }
        let start = self.zustand_dokument();
        if !matches!(watch, Watch::None) && start.is_none() {
            return Err(kennung("no-document").to_string());
        }
        let platz = grenze_usize("max-running") + grenze_usize("max-queued");
        let belegt: usize = self.jobs.iter().map(|j| j.input.len()).sum();
        if self.jobs.len() >= platz
            || belegt.saturating_add(input.len()) > grenze_usize("max-job-input")
        {
            return Err(kennung("too-many-jobs").to_string());
        }
        // Der Text der Statuszeile wird wie im Programm übersetzt (der Test-Host zeigt ihn nicht).
        let _ = self.texte.text(&self.sprache, label_key, label_args);
        self.letzter_job += 1;
        let id = self.letzter_job;
        self.jobs.push_back(Job {
            id,
            kind: kind.to_string(),
            input: input.to_vec(),
            watch,
            start,
            abgebrochen: false,
            abbruch_nach: self.abbruch_nach.take(),
        });
        Ok(id)
    }

    /// `job.cancel`: ein Job, der noch nicht lief, endet mit `cancelled`; unbekannt: nichts.
    pub(crate) fn job_abbrechen(&mut self, id: JobId) {
        if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
            j.abgebrochen = true;
        }
    }

    /// Ein Aufruf ohne Ergebnis, der im Job nichts tut: nur eine Protokollzeile.
    fn ignoriert(&mut self, call: &str) {
        let job = self.job_lauf.as_ref().map_or(0, |l| l.id).to_string();
        let text = t(
            "job-ignoriert",
            &[
                ("call", call),
                ("job", &job),
                ("code", kennung("not-in-job")),
            ],
        );
        self.protokoll.push((Level::Warning, text));
    }
}

impl TestHost {
    /// Der nächste gestartete Job sieht den Abbruch des Nutzers nach `checks` Abfragen von
    /// `job-ctx.cancelled` (die ersten `checks` Abfragen sind `false`, danach `true`; bei 0
    /// gleich zu Beginn). Ein abgebrochener Job endet mit `cancelled`, gleich was `run-job`
    /// zurückgab.
    pub fn cancel_job_after(&mut self, checks: u32) {
        self.z_mut().abbruch_nach = Some(checks);
    }

    /// Alle Werte, die Jobs mit `job-ctx.progress` meldeten (auf 0 bis 1 begrenzt, `None`
    /// unbestimmt), in der Reihenfolge der Meldungen.
    pub fn job_progress(&self) -> &[Option<f32>] {
        &self.z().job_fortschritt
    }

    /// Ein Schritt der Jobs wie im Programm (`deliver_jobs`): Ist ein Job fertig und kein langer
    /// Schritt offen, bekommt das Plug-in `on-job` (mit dem Stand des Dokuments **jetzt**);
    /// sonst läuft der nächste wartende Job (`run-job`), auch bei offenem langem Schritt – nur
    /// sein `on-job` wartet, bis der Schritt endet. `false`, wenn nichts zu tun ist.
    pub(crate) fn job_laufen(&mut self) -> bool {
        let z = self.z_mut();
        let lang = z.transaktion.as_ref().is_some_and(|t| t.lang);
        if !lang && let Some(fertig) = z.jobs_fertig.pop_front() {
            // Nur `done` wird zu `stale`.
            let ausgang = match fertig.ausgang {
                JobOutcome::Done(_) if !self.job_frisch(fertig.watch, fertig.start) => {
                    JobOutcome::Stale
                }
                a => a,
            };
            let id = fertig.id;
            self.aufruf(SCHREIBEN, |p| p.on_job(id, ausgang));
            return true;
        }
        let Some(job) = self.z_mut().jobs.pop_front() else {
            return false;
        };
        let ausgang = if job.abgebrochen {
            JobOutcome::Cancelled
        } else {
            self.job_ausfuehren(&job)
        };
        self.z_mut().jobs_fertig.push_back(FertigerJob {
            id: job.id,
            watch: job.watch,
            start: job.start,
            ausgang,
        });
        true
    }

    /// `run-job` in einer frischen Instanz.
    fn job_ausfuehren(&mut self, job: &Job) -> JobOutcome {
        let mut instanz = self
            .plugin
            .as_ref()
            .unwrap_or_else(|| panic!("{}", t("nicht-gestartet", &[])))
            .frisch();
        self.z_mut().job_lauf = Some(JobLauf {
            id: job.id,
            abfragen: 0,
            abbruch_nach: job.abbruch_nach,
            abgebrochen: job.abbruch_nach == Some(0),
        });
        let (kind, input) = (job.kind.clone(), job.input.clone());
        let r = super::aufruf_in(&mut self.zustand, &mut *instanz, SCHREIBEN, |p| {
            p.run_job(kind, input)
        });
        let abgebrochen = self.z_mut().job_ende.take().is_some_and(|l| l.abgebrochen);
        if abgebrochen {
            return JobOutcome::Cancelled;
        }
        let max = grenze_usize("max-bytes");
        match r {
            Ok(b) if b.len() > max => {
                JobOutcome::Crashed(t("ergebnis-gross", &[("max", &(max >> 20).to_string())]))
            }
            Ok(b) => JobOutcome::Done(b),
            Err(e) => JobOutcome::Failed(e),
        }
    }

    /// Passt das Ergebnis noch zum Dokument (`watch`, Stand beim Start `start`)?
    fn job_frisch(&self, watch: Watch, start: Option<DocState>) -> bool {
        let jetzt = self.z().zustand_dokument();
        match (watch, start, jetzt) {
            (Watch::None, _, _) => true,
            (Watch::Section, Some(a), Some(b)) => a.doc == b.doc && a.section == b.section,
            (Watch::Document, Some(a), Some(b)) => a.doc == b.doc && a.model == b.model,
            _ => false,
        }
    }
}

/// Die Importe innerhalb eines Jobs (wie `JobHost` im Programm).
pub(crate) struct ImJob<'a>(pub(crate) &'a mut Zustand);

impl ImJob<'_> {
    fn lauf(&mut self) -> &mut JobLauf {
        self.0
            .job_lauf
            .as_mut()
            .expect("ImJob nur während eines Jobs")
    }
}

impl Calls for ImJob<'_> {
    fn log_write(&mut self, level: Level, text: &str) {
        self.0.log_write(level, text);
    }
    fn i18n_text(&mut self, key: &str, args: &[(String, String)]) -> String {
        self.0.i18n_text(key, args)
    }
    fn ui_message(&mut self, _level: Level, _text: &str) {
        self.0.ignoriert("ui.message");
    }
    fn ui_open_dialog(&mut self, _d: &Dialog) -> Result<()> {
        nicht_im_job()
    }
    fn ui_close_dialog(&mut self, _id: &str) {
        self.0.ignoriert("ui.close-dialog");
    }
    fn ui_choose_file(&mut self, _m: FileMode, _f: &[FileFilter], _s: &str) -> RequestId {
        self.0.ignoriert("ui.choose-file");
        0
    }
    fn ui_status(&mut self, _s: &Status) {
        self.0.ignoriert("ui.status");
    }
    fn ui_progress(&mut self, _key: &str, _label_key: &str, _fraction: Option<f32>) {
        self.0.ignoriert("ui.progress");
    }
    fn ui_progress_done(&mut self, _key: &str) {
        self.0.ignoriert("ui.progress-done");
    }
    fn rights_request(&mut self, _r: Right) -> RequestId {
        self.0.ignoriert("rights.request");
        0
    }
    fn rights_granted(&mut self, _r: Right) -> bool {
        self.0.ignoriert("rights.granted");
        false
    }
    fn net_get(&mut self, _url: &str) -> Result<RequestId> {
        nicht_im_job()
    }
    fn document_get(&mut self) -> Option<Section> {
        self.0.ignoriert("document.get");
        None
    }
    fn document_begin(&mut self, _key: &str, _args: &[(String, String)]) -> Result<()> {
        nicht_im_job()
    }
    fn document_begin_long(&mut self, _key: &str, _args: &[(String, String)]) -> Result<()> {
        nicht_im_job()
    }
    fn document_set(&mut self, _s: &Section) -> Result<()> {
        nicht_im_job()
    }
    fn document_remove(&mut self) -> Result<()> {
        nicht_im_job()
    }
    fn document_commit(&mut self) -> Result<()> {
        nicht_im_job()
    }
    fn document_rollback(&mut self) {
        self.0.ignoriert("document.rollback");
    }
    fn document_state(&mut self) -> Option<DocState> {
        self.0.ignoriert("document.state");
        None
    }
    // Dateigriffe: nur lesen (die Griffe der Hauptinstanz).
    fn files_read(&mut self, h: u64) -> Result<Vec<u8>> {
        self.0.datei_lesen(h)
    }
    fn files_write(&mut self, _h: u64, _bytes: &[u8]) -> Result<()> {
        nicht_im_job()
    }
    fn files_size(&mut self, h: u64) -> Result<u64> {
        self.0.datei(h).map(|d| d.bytes.len() as u64)
    }
    fn files_read_at(&mut self, h: u64, offset: u64, len: u32) -> Result<Vec<u8>> {
        // Im Job prüft das Programm die Länge vor dem Griff.
        let max = grenze_usize("max-bytes");
        if len as usize > max {
            return Err(t("zu-gross", &[("max", &max.to_string())]));
        }
        self.0.datei_lesen_ab(h, offset, len)
    }
    fn files_append(&mut self, _h: u64, _bytes: &[u8]) -> Result<()> {
        nicht_im_job()
    }
    fn files_finish(&mut self, _h: u64) -> Result<()> {
        nicht_im_job()
    }
    fn files_abort(&mut self, _h: u64) {
        self.0.ignoriert("files.abort");
    }
    // Freigegebener Ordner: nicht im Job.
    fn folder_list(&mut self, _rel: &str) -> Result<Vec<String>> {
        nicht_im_job()
    }
    fn folder_read(&mut self, _rel: &str) -> Result<Vec<u8>> {
        nicht_im_job()
    }
    fn folder_write(&mut self, _rel: &str, _bytes: &[u8]) -> Result<()> {
        nicht_im_job()
    }
    fn folder_size(&mut self, _rel: &str) -> Result<u64> {
        nicht_im_job()
    }
    fn folder_read_at(&mut self, _rel: &str, _offset: u64, _len: u32) -> Result<Vec<u8>> {
        nicht_im_job()
    }
    fn folder_append(&mut self, _rel: &str, _bytes: &[u8]) -> Result<()> {
        nicht_im_job()
    }
    fn folder_finish(&mut self, _rel: &str) -> Result<()> {
        nicht_im_job()
    }
    fn folder_abort(&mut self, _rel: &str) {
        self.0.ignoriert("folder.abort");
    }
    // Eigener Datenordner: lesen und schreiben wie in einem schreibenden Aufruf.
    fn data_list(&mut self, a: Area, rel: &str) -> Result<Vec<String>> {
        self.0.data_list(a, rel)
    }
    fn data_size(&mut self, a: Area, rel: &str) -> Result<u64> {
        self.0.data_size(a, rel)
    }
    fn data_read(&mut self, a: Area, rel: &str) -> Result<Vec<u8>> {
        self.0.data_read(a, rel)
    }
    fn data_read_at(&mut self, a: Area, rel: &str, offset: u64, len: u32) -> Result<Vec<u8>> {
        self.0.data_read_at(a, rel, offset, len)
    }
    fn data_write(&mut self, a: Area, rel: &str, bytes: &[u8]) -> Result<()> {
        self.0.data_write(a, rel, bytes)
    }
    fn data_append(&mut self, a: Area, rel: &str, bytes: &[u8]) -> Result<()> {
        // Der Anhang gehört dem Job (verfällt mit seinem Ende).
        self.0.data_append(a, rel, bytes)
    }
    fn data_finish(&mut self, a: Area, rel: &str) -> Result<()> {
        self.0.data_finish(a, rel)
    }
    fn data_abort(&mut self, a: Area, rel: &str) {
        self.0.data_abort(a, rel);
    }
    fn data_remove(&mut self, a: Area, rel: &str) -> Result<()> {
        self.0.data_remove(a, rel)
    }
    fn data_usage(&mut self) -> u64 {
        self.0.data_usage()
    }
    // Jobs: kein Start aus einem Job; der eigene Fortschritt und das Abbruch-Merkmal.
    fn job_start(
        &mut self,
        _kind: &str,
        _input: &[u8],
        _label_key: &str,
        _label_args: &[(String, String)],
        _watch: Watch,
    ) -> Result<JobId> {
        nicht_im_job()
    }
    fn job_cancel(&mut self, _id: JobId) {
        self.0.ignoriert("job.cancel");
    }
    fn job_ctx_progress(&mut self, fraction: Option<f32>) {
        self.0.job_fortschritt.push(anteil(fraction));
    }
    fn job_ctx_cancelled(&mut self) -> bool {
        let l = self.lauf();
        if l.abgebrochen {
            return true;
        }
        l.abfragen = l.abfragen.saturating_add(1);
        // Nach der n-ten Abfrage bricht der Nutzer ab.
        if l.abbruch_nach == Some(l.abfragen) {
            l.abgebrochen = true;
        }
        false
    }
    // Modell und Körper: im Job nicht erlaubt.
    fn model_sketches(&mut self) -> Result<Vec<SketchInfo>> {
        nicht_im_job()
    }
    fn model_profiles(&mut self, _sketch: u64) -> Result<Vec<Profile>> {
        nicht_im_job()
    }
    fn model_bodies(&mut self) -> Result<Vec<BodyInfo>> {
        nicht_im_job()
    }
    fn model_distance(&mut self, _a: u64, _b: u64) -> Result<f64> {
        nicht_im_job()
    }
    fn model_interference(&mut self, _a: u64, _b: u64) -> Result<f64> {
        nicht_im_job()
    }
    fn model_highlight(&mut self, _bodies: &[u64]) {
        self.0.ignoriert("model.highlight");
    }
    fn model_profile(&mut self, _sketch: u64, key: &str) -> Result<Option<Profile>> {
        // Die Länge der Kennung prüft das Programm vor dem Dienst.
        if key.len() > grenze_usize("max-profile-key-bytes") {
            return Ok(None);
        }
        nicht_im_job()
    }
    fn bodies_insert(&mut self, _r: &BodyRecipe, _p: &BodyProps, _params: &[u8]) -> Result<u64> {
        nicht_im_job()
    }
    fn bodies_insert_compound(
        &mut self,
        _r: &CompoundRecipe,
        _p: &BodyProps,
        _params: &[u8],
    ) -> Result<u64> {
        nicht_im_job()
    }
    fn bodies_replace_compound(
        &mut self,
        _body: u64,
        _r: &CompoundRecipe,
        _p: &BodyProps,
        _params: &[u8],
    ) -> Result<()> {
        nicht_im_job()
    }
    fn bodies_replace(
        &mut self,
        _body: u64,
        _r: &BodyRecipe,
        _p: &BodyProps,
        _params: &[u8],
    ) -> Result<()> {
        nicht_im_job()
    }
    fn bodies_remove(&mut self, _body: u64) -> Result<()> {
        nicht_im_job()
    }
    fn bodies_own(&mut self) -> Result<Vec<BodyInfo>> {
        nicht_im_job()
    }
    // Zeichenfläche: die Bytes prüft das Programm vor dem Dienst, dann `not-in-job`.
    fn canvas_upsert(&mut self, ws: &str, layer: &str, elements: &[u8]) -> Result<()> {
        super::flaeche::texte_pruefen(ws, Some(layer))?;
        super::flaeche::zeichenbytes(elements, draw::read_elements)?;
        nicht_im_job()
    }
    fn canvas_remove(&mut self, ws: &str, layer: &str, ids: &[u8]) -> Result<()> {
        super::flaeche::texte_pruefen(ws, Some(layer))?;
        super::flaeche::zeichenbytes(ids, draw::read_ids)?;
        nicht_im_job()
    }
    fn canvas_clear_layer(&mut self, ws: &str, layer: &str) -> Result<()> {
        super::flaeche::texte_pruefen(ws, Some(layer))?;
        nicht_im_job()
    }
    fn canvas_set_layers(&mut self, ws: &str, layers: &[LayerInfo]) -> Result<()> {
        super::flaeche::texte_pruefen(ws, None)?;
        super::flaeche::ebenen_pruefen(layers)?;
        nicht_im_job()
    }
    fn canvas_set_snap_points(&mut self, ws: &str, layer: &str, points: &[u8]) -> Result<()> {
        super::flaeche::texte_pruefen(ws, Some(layer))?;
        super::flaeche::zeichenbytes(points, draw::read_points)?;
        nicht_im_job()
    }
    fn canvas_set_drag_layer(&mut self, ws: &str, ids: &[u8]) -> Result<()> {
        super::flaeche::texte_pruefen(ws, None)?;
        super::flaeche::zeichenbytes(ids, draw::read_ids)?;
        nicht_im_job()
    }
    fn canvas_set_selection(&mut self, ws: &str, ids: &[u8]) -> Result<()> {
        super::flaeche::texte_pruefen(ws, None)?;
        super::flaeche::zeichenbytes(ids, draw::read_ids)?;
        nicht_im_job()
    }
    fn canvas_set_cursor_hint(&mut self, _text_key: &str) {}
    fn canvas_fit_view(&mut self, _ws: &str) {}
    fn canvas_set_grid(&mut self, ws: &str, spacing: f64) -> Result<()> {
        super::flaeche::texte_pruefen(ws, None)?;
        super::flaeche::raster_pruefen(spacing)?;
        nicht_im_job()
    }
    fn canvas_want_hover(&mut self, _ws: &str, _on: bool) {}
    fn canvas_begin_tool(&mut self, ws: &str) -> Result<()> {
        super::flaeche::texte_pruefen(ws, None)?;
        nicht_im_job()
    }
    fn canvas_end_tool(&mut self, _ws: &str) {}
    fn settings_get(&mut self, _key: &str) -> Option<String> {
        self.0.ignoriert("settings.get");
        None
    }
    fn clipboard_write_text(&mut self, text: &str) -> Result<()> {
        // Die Länge prüft das Programm vor dem Kopieren, also vor `not-in-job`.
        if text.len() > grenze_usize("max-clipboard") {
            return Err(t("zwischenablage-gross", &[]));
        }
        nicht_im_job()
    }
}
