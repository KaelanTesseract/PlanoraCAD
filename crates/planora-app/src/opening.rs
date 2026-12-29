//! Ein Dokument im Hintergrund öffnen, abbrechbar (T-B7, siehe [`crate::background`]): Lesen,
//! Rechnen und Vernetzen laufen in einem Arbeitsthread, erst danach entsteht der Tab. Sperre,
//! Autosicherung und Plug-in-Daten bleiben Sache von [`Workspace::open_document`].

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

/// Ein Dokument, das gerade öffnet. Fallenlassen bricht es ab.
pub(crate) struct Opening {
    path: NodePath,
    /// Ohne Inhalt: nicht lesbar. Dann öffnet das Hauptfenster und nennt den Grund.
    job: Job<Option<(Loaded, Done)>>,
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

/// Liest den neuesten Stand, den [`Workspace::open_document`] nehmen wird, und rechnet ihn.
fn load(dir: &Path, cancel: &Arc<AtomicBool>) -> Option<(Loaded, Done)> {
    let (info, _) = peek(dir).ok()?;
    let version = info.tip(&info.active_branch)?;
    let (snapshot, notes) = read_version_noted(dir, version).ok()?;
    let copy = snapshot.clone();
    let done = Done::of(cancel, || {
        let _ = AppState::from_snapshot(copy);
    })?;
    let loaded = Loaded {
        version,
        snapshot,
        notes,
    };
    Some((loaded, done))
}

/// Beginnt mit `path`; ein anderes Öffnen endet. `false`: Es gibt kein solches Dokument.
pub(crate) fn start(ws: &mut Workspace, path: &NodePath) -> bool {
    let Some(dir) = ws.library.as_ref().and_then(|l| l.document_dir(path).ok()) else {
        return false;
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let (flag, wait) = (Arc::clone(&cancel), held());
    ws.opening = Some(Opening {
        path: path.clone(),
        job: Job::spawn(move |_| {
            wait(&flag);
            load(&dir, &flag)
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
        Some((loaded, done)) => {
            done.replay(|| crate::project_actions::opened(ws, &o.path, Some(loaded)));
        }
        None => crate::project_actions::opened(ws, &o.path, None),
    }
}
