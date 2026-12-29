//! Ein Dokument oder eine alte Version im Hintergrund öffnen, eine Version oder den Stand nach
//! einem Absturz im Hintergrund wiederherstellen, abbrechbar (T-B7, siehe [`crate::background`]): Lesen, Rechnen und Vernetzen laufen in einem Arbeitsthread, erst danach
//! entsteht der Tab. Sperre, Autosicherung und Plug-in-Daten bleiben Sache von
//! [`Workspace::open_document`] und [`Workspace::open_version`].

use crate::background::{Done, PATIENCE, held};
use crate::jobs::{Job, Poll};
use crate::state::AppState;
use crate::workspace::Workspace;
use planora_feature::Snapshot;
use planora_i18n::tr;
use planora_project::docstore::{peek, read_version_noted};
use planora_project::library::NodePath;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Der gelesene Stand eines Dokuments.
pub(crate) struct Loaded {
    pub(crate) version: u32,
    pub(crate) snapshot: Snapshot,
    pub(crate) notes: Vec<String>,
}

/// Was geöffnet wird und was das Hauptfenster danach damit tut.
#[derive(Clone, Copy, Debug)]
pub(crate) enum What {
    /// Der neueste Stand ([`crate::project_actions::opened`]).
    Latest,
    /// Eine alte Version als Ansicht ([`crate::versions_panel::open_version`]).
    Version(u32),
    /// Eine alte Version zum Bearbeiten ([`crate::versions_panel::branch_from`]).
    Branch(u32),
    /// Der neueste Stand trotz Sperre, dazu die Version, die geöffnet werden sollte.
    TakeOver(Option<u32>),
    /// Version `n` im Tab wiederherstellen ([`crate::versions_panel::restore`]).
    Restore { tab: u64, n: u32 },
    /// Die Autosicherung in den Tab übernehmen ([`crate::prompts`]); `edits`: der Bearbeitungsstand
    /// des Tabs beim Start.
    Recover { tab: u64, edits: u64 },
}

impl What {
    /// Die Versionen, die zu lesen sind (`None`: die neueste).
    fn versions(self) -> Vec<Option<u32>> {
        match self {
            What::Latest => vec![None],
            What::Version(n) | What::Branch(n) | What::Restore { n, .. } => vec![Some(n)],
            What::Recover { .. } => Vec::new(),
            What::TakeOver(n) => [None].into_iter().chain(n.map(Some)).collect(),
        }
    }

    fn restores(self) -> bool {
        matches!(self, What::Restore { .. } | What::Recover { .. })
    }
}

/// Woher der Arbeitsthread die Stände nimmt.
enum Source {
    /// Aus dem Ordner des Dokuments.
    Folder(PathBuf),
    /// Aus der schon gelesenen Autosicherung.
    Autosave(Box<Snapshot>),
}

/// Ein Dokument, das gerade öffnet. Fallenlassen bricht es ab.
pub(crate) struct Opening {
    path: NodePath,
    what: What,
    /// Ohne Inhalt: nicht lesbar. Dann öffnet das Hauptfenster und nennt den Grund.
    job: Job<Option<(Vec<Loaded>, Done)>>,
    cancel: Arc<AtomicBool>,
}

impl Opening {
    pub(crate) fn name(&self) -> String {
        crate::workspace::display_name(&self.path)
    }

    /// Was unten im Hauptfenster steht, solange gerechnet wird.
    pub(crate) fn text(&self) -> String {
        if self.what.restores() {
            tr!("background-restoring", name = self.name())
        } else {
            tr!("background-opening", name = self.name())
        }
    }

    /// Übernimmt gerade die Autosicherung von Tab `tab`.
    pub(crate) fn recovers(&self, tab: u64) -> bool {
        matches!(self.what, What::Recover { tab: t, .. } if t == tab)
    }

    pub(crate) fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Liest die Stände, die das Hauptfenster nehmen wird, und rechnet sie.
fn load(dir: &Path, what: What, cancel: &Arc<AtomicBool>) -> Option<(Vec<Loaded>, Done)> {
    let mut all = Vec::new();
    for version in what.versions() {
        let version = match version {
            Some(n) => n,
            None => {
                let (info, _) = peek(dir).ok()?;
                info.tip(&info.active_branch)?
            }
        };
        let Ok((snapshot, notes)) = read_version_noted(dir, version) else {
            break;
        };
        all.push(Loaded {
            version,
            snapshot,
            notes,
        });
    }
    if all.is_empty() {
        return None;
    }
    let copies = all.iter().map(|l| l.snapshot.clone()).collect();
    let done = compute(copies, cancel)?;
    Some((all, done))
}

fn compute(copies: Vec<Snapshot>, cancel: &Arc<AtomicBool>) -> Option<Done> {
    Done::of(cancel, || {
        for copy in copies {
            let _ = AppState::from_snapshot(copy);
        }
    })
}

/// Beginnt mit `path`; ein anderes Öffnen endet. `false`: Es gibt kein solches Dokument.
pub(crate) fn start(ws: &mut Workspace, path: &NodePath, what: What) -> bool {
    let Some(dir) = ws.library.as_ref().and_then(|l| l.document_dir(path).ok()) else {
        return false;
    };
    begin(ws, path, what, Source::Folder(dir));
    true
}

/// Rechnet die angebotene Autosicherung des Tabs `tab`; das Angebot bleibt bis zum Einspielen
/// bestehen. `false`: nicht im Hintergrund möglich.
pub(crate) fn recover(ws: &mut Workspace, tab: u64) -> bool {
    let Some(t) = ws.tabs.iter().find(|t| t.id == tab) else {
        return false;
    };
    let (Some(path), Some(offer)) = (t.path.clone(), &t.pending_autosave) else {
        return false;
    };
    let copy = Box::new(offer.snapshot.clone());
    let edits = t.state.document.edit_count();
    begin(
        ws,
        &path,
        What::Recover { tab, edits },
        Source::Autosave(copy),
    );
    true
}

fn begin(ws: &mut Workspace, path: &NodePath, what: What, source: Source) {
    let cancel = Arc::new(AtomicBool::new(false));
    let (flag, wait) = (Arc::clone(&cancel), held());
    ws.opening = Some(Opening {
        path: path.clone(),
        what,
        job: Job::spawn(move |_| {
            wait(&flag);
            match source {
                Source::Folder(dir) => load(&dir, what, &flag),
                Source::Autosave(copy) => Some((Vec::new(), compute(vec![*copy], &flag)?)),
            }
        }),
        cancel,
    });
    finish(ws, PATIENCE);
}

/// Einmal je Bild: Ist das Dokument fertig, entsteht sein Tab.
pub(crate) fn serve(ws: &mut Workspace) {
    finish(ws, Duration::ZERO);
}

fn finish(ws: &mut Workspace, wait: Duration) {
    let Some(o) = &ws.opening else { return };
    if o.cancel.load(Ordering::Relaxed) {
        let text = if o.what.restores() {
            tr!("background-restoring-cancelled")
        } else {
            tr!("background-opening-cancelled")
        };
        ws.opening = None;
        let state = &mut ws.active_tab_mut().state;
        state.info = Some(text);
        state.info_until = None;
        return;
    }
    let result = match o.job.wait_for(wait) {
        Poll::Pending => return,
        Poll::Ready(r) => r,
        Poll::Lost => None,
    };
    let Some(o) = ws.opening.take() else { return };
    match result {
        Some((loaded, done)) => done.replay(|| open(ws, &o.path, o.what, loaded)),
        None => open(ws, &o.path, o.what, Vec::new()),
    }
}

/// Öffnet im Hauptfenster; was `loaded` nicht enthält, liest und rechnet es selbst.
pub(crate) fn open(ws: &mut Workspace, path: &NodePath, what: What, mut loaded: Vec<Loaded>) {
    match what {
        What::Latest => crate::project_actions::opened(ws, path, loaded.pop()),
        What::Version(n) => crate::versions_panel::version_opened(ws, path, n, loaded.pop()),
        What::Branch(n) => crate::versions_panel::branch_opened(ws, path, n, loaded.pop()),
        What::Restore { tab, n } => crate::versions_panel::version_restored(ws, tab, n),
        What::Recover { tab, edits } => {
            let now = ws.tabs.iter().find(|t| t.id == tab);
            match now.map(|t| t.state.document.edit_count()) {
                Some(n) if n == edits => ws.apply_autosave(tab),
                // Inzwischen bearbeitet: nichts überschreiben, das Angebot steht wieder an.
                Some(_) => {
                    ws.active_tab_mut().state.message = Some(tr!("background-changed"));
                }
                None => {}
            }
        }
        What::TakeOver(version) => {
            // Eine nicht lesbare alte Version fehlt; das Hauptfenster nennt dann den Grund.
            let view = (loaded.len() > 1).then(|| loaded.pop()).flatten();
            crate::prompts::taken_over(ws, path, version, loaded.pop(), view);
        }
    }
}
