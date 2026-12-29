//! Ein Dokument oder eine alte Version im Hintergrund öffnen, abbrechbar (T-B7, siehe
//! [`crate::background`]): Lesen, Rechnen und Vernetzen laufen in einem Arbeitsthread, erst danach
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
use std::path::Path;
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
}

impl What {
    /// Die Versionen, die zu lesen sind (`None`: die neueste).
    fn versions(self) -> Vec<Option<u32>> {
        match self {
            What::Latest => vec![None],
            What::Version(n) | What::Branch(n) => vec![Some(n)],
            What::TakeOver(n) => [None].into_iter().chain(n.map(Some)).collect(),
        }
    }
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
    let copies: Vec<Snapshot> = all.iter().map(|l| l.snapshot.clone()).collect();
    let done = Done::of(cancel, || {
        for copy in copies {
            let _ = AppState::from_snapshot(copy);
        }
    })?;
    Some((all, done))
}

/// Beginnt mit `path`; ein anderes Öffnen endet. `false`: Es gibt kein solches Dokument.
pub(crate) fn start(ws: &mut Workspace, path: &NodePath, what: What) -> bool {
    let Some(dir) = ws.library.as_ref().and_then(|l| l.document_dir(path).ok()) else {
        return false;
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let (flag, wait) = (Arc::clone(&cancel), held());
    ws.opening = Some(Opening {
        path: path.clone(),
        what,
        job: Job::spawn(move |_| {
            wait(&flag);
            load(&dir, what, &flag)
        }),
        cancel,
    });
    finish(ws, PATIENCE);
    true
}

/// Einmal je Bild: Ist das Dokument fertig, entsteht sein Tab.
pub(crate) fn serve(ws: &mut Workspace) {
    finish(ws, Duration::ZERO);
}

fn finish(ws: &mut Workspace, wait: Duration) {
    let Some(o) = &ws.opening else { return };
    if o.cancel.load(Ordering::Relaxed) {
        ws.opening = None;
        ws.active_tab_mut().state.info = Some(tr!("background-opening-cancelled"));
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
        What::TakeOver(version) => {
            // Eine nicht lesbare alte Version fehlt; das Hauptfenster nennt dann den Grund.
            let view = (loaded.len() > 1).then(|| loaded.pop()).flatten();
            crate::prompts::taken_over(ws, path, version, loaded.pop(), view);
        }
    }
}
