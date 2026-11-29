use std::path::{Path, PathBuf};

use crate::cmd::{git, git_search_up};

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct RepoLocation {
    pub path: PathBuf,
    /// The enclosing repository when this one is a submodule.
    pub parent: Option<PathBuf>,
}

/// Finds the repositories under `root`: the root itself when it is inside a repo,
/// its immediate child repos, and every initialized submodule (recursively).
/// Order is stable: top level by directory name (case-insensitive), each repo
/// followed by its submodules sorted by path.
pub fn discover(root: &Path) -> Vec<RepoLocation> {
    let mut tops: Vec<PathBuf> = Vec::new();

    if root.join(".git").exists() {
        tops.push(root.to_path_buf());
    } else if let Ok(out) = git_search_up(root, &["rev-parse", "--show-toplevel"]) {
        let top = String::from_utf8_lossy(&out);
        tops.push(PathBuf::from(top.trim_end_matches('\n')));
    }

    let mut children: Vec<PathBuf> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join(".git").exists())
        .collect();
    children.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    for c in children {
        if !tops.contains(&c) {
            tops.push(c);
        }
    }

    let mut out: Vec<RepoLocation> = Vec::new();
    for top in tops {
        // A child that an earlier repo already emitted as its submodule stays nested.
        if !out.iter().any(|l| l.path == top) {
            push_with_submodules(&mut out, top, None);
        }
    }
    out
}

fn push_with_submodules(out: &mut Vec<RepoLocation>, path: PathBuf, parent: Option<PathBuf>) {
    out.push(RepoLocation { path: path.clone(), parent });
    for sub in submodule_paths(&path) {
        push_with_submodules(out, sub, Some(path.clone()));
    }
}

/// Initialized submodules of `repo`, sorted by path. An uninitialized one has no
/// `.git` in its directory and is skipped.
fn submodule_paths(repo: &Path) -> Vec<PathBuf> {
    if !repo.join(".gitmodules").exists() {
        return Vec::new();
    }
    let Ok(out) = git(
        repo,
        &["config", "-f", ".gitmodules", "-z", "--get-regexp", r"^submodule\..*\.path$"],
    ) else {
        return Vec::new();
    };
    // Entries are `key\nvalue\0`.
    let mut paths: Vec<PathBuf> = out
        .split(|b| *b == 0)
        .filter_map(|entry| {
            let nl = entry.iter().position(|b| *b == b'\n')?;
            Some(String::from_utf8_lossy(&entry[nl + 1..]).into_owned())
        })
        .map(|rel| repo.join(rel))
        .filter(|p| p.join(".git").exists())
        .collect();
    paths.sort();
    paths
}

/// The branch a repo's work is measured against: `origin/HEAD`, else the first of
/// `main`, `master`, `dev` that exists locally.
pub fn default_branch(repo: &Path) -> Option<String> {
    default_branch_in(repo, &git_dir_of(repo))
}

/// Resolves a repo's git directory from the filesystem: `.git` itself, or the
/// target of a `.git` file's `gitdir:` line (worktrees and submodules).
pub(crate) fn git_dir_of(repo: &Path) -> PathBuf {
    let dot_git = repo.join(".git");
    let resolved = std::fs::read_to_string(&dot_git)
        .ok()
        .and_then(|c| c.lines().find_map(|l| l.strip_prefix("gitdir:").map(|d| repo.join(d.trim()))))
        .unwrap_or(dot_git);
    resolved.canonicalize().unwrap_or(resolved)
}

pub(crate) fn default_branch_in(repo: &Path, git_dir: &Path) -> Option<String> {
    match default_branch_from_files(git_dir) {
        Some(found) => found,
        None => default_branch_from_git(repo),
    }
}

/// Reads refs directly to save process spawns. The outer `None` means the layout
/// (reftable, linked worktree) is not understood and git must be asked instead.
fn default_branch_from_files(git_dir: &Path) -> Option<Option<String>> {
    if git_dir.join("reftable").exists() || git_dir.join("commondir").exists() {
        return None;
    }
    if let Ok(head) = std::fs::read_to_string(git_dir.join("refs/remotes/origin/HEAD")) {
        if let Some(b) = head.trim().strip_prefix("ref: refs/remotes/origin/").filter(|b| !b.is_empty()) {
            return Some(Some(b.to_string()));
        }
    }
    let packed = std::fs::read_to_string(git_dir.join("packed-refs")).unwrap_or_default();
    let found = ["main", "master", "dev"].into_iter().find(|b| {
        git_dir.join("refs/heads").join(b).is_file()
            || packed.lines().any(|l| l.split_once(' ').is_some_and(|(_, r)| r == format!("refs/heads/{b}")))
    });
    Some(found.map(str::to_string))
}

fn default_branch_from_git(repo: &Path) -> Option<String> {
    if let Ok(out) = git(repo, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]) {
        let name = String::from_utf8_lossy(&out);
        let name = name.trim();
        if let Some(branch) = name.strip_prefix("origin/").filter(|b| !b.is_empty()) {
            return Some(branch.to_string());
        }
    }
    ["main", "master", "dev"]
        .into_iter()
        .find(|b| git(repo, &["show-ref", "--verify", "--quiet", &format!("refs/heads/{b}")]).is_ok())
        .map(str::to_string)
}
