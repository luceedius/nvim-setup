use std::path::{Component, Path, PathBuf};

use crate::Error;
use crate::cmd::git;

fn run_with_paths(repo: &Path, base: &[&str], paths: &[String]) -> Result<(), Error> {
    // A bare `--` would make git act on the whole tree.
    if paths.is_empty() {
        return Ok(());
    }
    let mut args: Vec<&str> = base.to_vec();
    args.push("--");
    args.extend(paths.iter().map(String::as_str));
    git(repo, &args).map(drop)
}

pub fn stage(repo: &Path, paths: &[String]) -> Result<(), Error> {
    run_with_paths(repo, &["add", "-A"], paths)
}

pub fn unstage(repo: &Path, paths: &[String]) -> Result<(), Error> {
    // `restore --staged` needs a HEAD to restore from.
    let unborn = git(repo, &["rev-parse", "--verify", "-q", "HEAD"]).is_err();
    if unborn {
        run_with_paths(repo, &["rm", "--cached", "-r", "-q"], paths)
    } else {
        run_with_paths(repo, &["restore", "--staged"], paths)
    }
}

/// Reverts `tracked` paths in the worktree to their index content and deletes
/// `untracked` ones. Every untracked path is validated before any is deleted.
pub fn discard(repo: &Path, tracked: &[String], untracked: &[String]) -> Result<(), Error> {
    let doomed = untracked
        .iter()
        .map(|p| Ok((p, resolve_inside(repo, p)?)))
        .collect::<Result<Vec<_>, Error>>()?;
    run_with_paths(repo, &["restore", "--worktree"], tracked)?;
    let mut dirs = Vec::new();
    for (rel, path) in doomed {
        let Some(path) = path else { continue };
        let remove_err = |source| Error::Remove { path: path.display().to_string(), source };
        if std::fs::symlink_metadata(&path).map_err(remove_err)?.is_dir() {
            dirs.push(rel.clone());
        } else {
            std::fs::remove_file(&path).map_err(remove_err)?;
        }
    }
    // A directory may hold ignored files (`.env`), which `git clean` without `-x` keeps.
    run_with_paths(repo, &["clean", "-f", "-d", "-q"], &dirs)
}

fn is_dot_git(name: &std::ffi::OsStr) -> bool {
    name.to_string_lossy().eq_ignore_ascii_case(".git")
}

pub(crate) fn has_git_entry(dir: &Path) -> bool {
    std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| is_dot_git(&e.file_name()))
}

/// True when `dir` or anything below it (symlinks not followed) is named `.git`.
pub(crate) fn contains_nested_repo(dir: &Path) -> bool {
    std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| {
        is_dot_git(&e.file_name()) || (e.file_type().is_ok_and(|t| t.is_dir()) && contains_nested_repo(&e.path()))
    })
}

/// The on-disk entry for `rel`, or `None` when it no longer exists. The entry's
/// parent directory is canonicalized but the entry itself is not, so a symlink
/// is judged (and later removed) as a link rather than as its target.
fn resolve_inside(repo: &Path, rel: &str) -> Result<Option<PathBuf>, Error> {
    let escape = || Error::PathEscape(rel.to_string());
    let rel_path = Path::new(rel.trim_end_matches('/'));
    // Status never reports `..`; rejecting it lexically also covers paths whose
    // intermediate directories don't exist and so can't be canonicalized.
    // Case-insensitive filesystems reach `.git` through `.GIT`, which a byte-exact
    // `starts_with` on the resolved path would miss.
    let forbidden = |c: Component| match c {
        Component::ParentDir => true,
        Component::Normal(n) => n.to_string_lossy().eq_ignore_ascii_case(".git"),
        _ => false,
    };
    if rel_path.is_absolute() || rel_path.components().any(forbidden) {
        return Err(escape());
    }
    let root = repo.canonicalize()?;
    let joined = root.join(rel_path);
    let name = joined.file_name().ok_or_else(escape)?;
    let parent = match joined.parent().expect("a joined path has a parent").canonicalize() {
        Ok(p) => p,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let resolved = parent.join(name);
    if resolved == root || !resolved.starts_with(&root) {
        return Err(escape());
    }
    // The lexical name check can be bypassed through a symlinked directory, so
    // judge the resolved route too: it must avoid `.git` and nested repositories.
    let below_root = resolved.strip_prefix(&root).expect("checked by starts_with");
    if below_root.components().any(|c| is_dot_git(c.as_os_str())) {
        return Err(escape());
    }
    let mut dir = root.clone();
    for c in below_root.parent().into_iter().flat_map(Path::components) {
        dir.push(c);
        if has_git_entry(&dir) {
            return Err(Error::NestedRepo(rel.to_string()));
        }
    }
    if resolved.is_dir() && !resolved.is_symlink() && contains_nested_repo(&resolved) {
        return Err(Error::NestedRepo(rel.to_string()));
    }
    Ok(std::fs::symlink_metadata(&resolved).is_ok().then_some(resolved))
}
