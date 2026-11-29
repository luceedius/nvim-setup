use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use std::path::Path;

use crate::discover::{RepoLocation, discover};
use crate::status::{Repo, status};

/// Status of one repo; a failure becomes an error row so it never hides its siblings.
pub fn load_repo(loc: &RepoLocation) -> Repo {
    status(loc).unwrap_or_else(|e| Repo {
        path: loc.path.clone(),
        parent: loc.parent.clone(),
        name: loc.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        git_dir: loc.path.join(".git"),
        branch: None,
        detached: false,
        unborn: false,
        upstream: None,
        ahead: 0,
        behind: 0,
        default_branch: None,
        staged: Vec::new(),
        unstaged: Vec::new(),
        untracked_collapsed: false,
        error: Some(e.summary()),
        error_detail: Some(e.to_string()),
    })
}

/// Worker count for workspace refreshes: status is dominated by waiting on git
/// processes, so oversubscribing the cores pays off up to a point.
pub fn default_concurrency() -> usize {
    std::thread::available_parallelism().map_or(8, |n| n.get()).min(16)
}

/// Statuses of every repo under `root`, in `discover` order, computed by up to
/// `concurrency` parallel workers. Once `cancelled` returns true, workers stop
/// picking up repos and the result holds only those already loaded.
pub fn refresh_workspace(root: &Path, concurrency: usize, cancelled: &(dyn Fn() -> bool + Sync)) -> Vec<Repo> {
    let locs = discover(root);
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<Repo>>> = locs.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..concurrency.clamp(1, locs.len().max(1)) {
            scope.spawn(|| {
                loop {
                    if cancelled() {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(loc) = locs.get(i) else { break };
                    *slots[i].lock().unwrap() = Some(load_repo(loc));
                }
            });
        }
    });
    slots.into_iter().filter_map(|s| s.into_inner().unwrap()).collect()
}
