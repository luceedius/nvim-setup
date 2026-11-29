use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;

use crate::cmd::git;
use crate::discover::{RepoLocation, default_branch_in, git_dir_of};
use crate::mutate::{contains_nested_repo, has_git_entry};
use crate::Error;

/// Untracked files larger than this get no line count rather than a partial one.
const READ_CAP: u64 = 1 << 20;
/// A NUL within this prefix marks a file as binary (same heuristic as git).
const BINARY_SNIFF: usize = 8 << 10;
/// What staged changes of a repo without commits are measured against.
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
/// Past this many untracked files, untracked directories are listed as one entry each.
const UNTRACKED_LIMIT: usize = 2000;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct FileChange {
    pub path: String,
    pub orig_path: Option<String>,
    /// `M A D R C T` for tracked changes, `U` untracked, `!` unmerged.
    pub status: char,
    /// `None` for binary files, untracked directories and oversized files.
    pub added: Option<u32>,
    pub removed: Option<u32>,
    pub submodule: Option<SubmoduleChange>,
    /// An untracked directory entry holding another repository, which discard must leave alone.
    pub nested_repo: bool,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SubmoduleChange {
    NewCommits,
    ModifiedContent,
    NewCommitsAndModifiedContent,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Repo {
    pub path: PathBuf,
    pub parent: Option<PathBuf>,
    pub name: String,
    pub git_dir: PathBuf,
    pub branch: Option<String>,
    pub detached: bool,
    pub unborn: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub default_branch: Option<String>,
    pub staged: Vec<FileChange>,
    pub unstaged: Vec<FileChange>,
    /// Untracked files exceeded the limit, so untracked directories are single `dir/` entries.
    pub untracked_collapsed: bool,
    /// First line of git's message when status failed.
    pub error: Option<String>,
    /// The full failure, failing command included.
    pub error_detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParsedStatus {
    pub branch: Option<String>,
    pub detached: bool,
    pub unborn: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub staged: Vec<FileChange>,
    pub unstaged: Vec<FileChange>,
}

fn change(path: &str, orig: Option<&str>, status: char, submodule: Option<SubmoduleChange>) -> FileChange {
    FileChange {
        path: path.to_string(),
        orig_path: orig.map(str::to_string),
        status,
        added: None,
        removed: None,
        submodule,
        nested_repo: false,
    }
}

/// `sub` is `N...` or `S<commit><tracked><untracked>`.
fn submodule_change(sub: &str) -> Option<SubmoduleChange> {
    let b = sub.as_bytes();
    if b.first() != Some(&b'S') || b.len() < 4 {
        return None;
    }
    let commits = b[1] == b'C';
    let content = b[2] == b'M' || b[3] == b'U';
    match (commits, content) {
        (true, true) => Some(SubmoduleChange::NewCommitsAndModifiedContent),
        (true, false) => Some(SubmoduleChange::NewCommits),
        (false, true) => Some(SubmoduleChange::ModifiedContent),
        (false, false) => None,
    }
}

/// Parses `git status --porcelain=v2 -z --branch`. Only NUL separates records,
/// so each record is split into a fixed number of fields and the remainder is the path.
pub fn parse_porcelain_v2(raw: &[u8]) -> ParsedStatus {
    let mut out = ParsedStatus::default();
    let mut records = raw.split(|b| *b == 0).map(String::from_utf8_lossy);

    while let Some(rec) = records.next() {
        if let Some(header) = rec.strip_prefix("# ") {
            parse_header(&mut out, header);
        } else if let Some(path) = rec.strip_prefix("? ") {
            out.unstaged.push(change(path, None, 'U', None));
        } else if rec.starts_with("1 ") || rec.starts_with("2 ") {
            let renamed = rec.starts_with('2');
            let f: Vec<&str> = rec.splitn(if renamed { 10 } else { 9 }, ' ').collect();
            if f.len() < 9 + usize::from(renamed) {
                continue;
            }
            // The original path of a rename/copy is its own NUL-terminated record.
            let orig = if renamed { records.next() } else { None };
            let sub = submodule_change(f[2]);
            let path = f[f.len() - 1];
            let xy = f[1].as_bytes();
            if xy.len() != 2 {
                continue;
            }
            if xy[0] != b'.' {
                out.staged.push(change(path, orig.as_deref(), xy[0] as char, sub.clone()));
            }
            if xy[1] != b'.' {
                out.unstaged.push(change(path, orig.as_deref(), xy[1] as char, sub));
            }
        } else if rec.starts_with("u ") {
            let f: Vec<&str> = rec.splitn(11, ' ').collect();
            if f.len() == 11 {
                out.unstaged.push(change(f[10], None, '!', None));
            }
        }
    }
    out
}

fn parse_header(out: &mut ParsedStatus, header: &str) {
    let Some((key, value)) = header.split_once(' ') else { return };
    match key {
        "branch.oid" => out.unborn = value == "(initial)",
        "branch.head" if value == "(detached)" => out.detached = true,
        "branch.head" => out.branch = Some(value.to_string()),
        "branch.upstream" => out.upstream = Some(value.to_string()),
        "branch.ab" => {
            let mut it = value.split(' ');
            out.ahead = it.next().and_then(|a| a.trim_start_matches('+').parse().ok()).unwrap_or(0);
            out.behind = it.next().and_then(|b| b.trim_start_matches('-').parse().ok()).unwrap_or(0);
        }
        _ => {}
    }
}

type Counts = HashMap<String, (Option<u32>, Option<u32>)>;

/// Parses `git diff --numstat -z`, keyed by the new path. Entries are
/// `added\tremoved\tpath\0`, or `added\tremoved\t\0old\0new\0` for renames.
fn parse_numstat(raw: &[u8]) -> Counts {
    let mut counts = Counts::new();
    let mut records = raw.split(|b| *b == 0).map(String::from_utf8_lossy);
    while let Some(rec) = records.next() {
        let mut f = rec.splitn(3, '\t');
        let (Some(a), Some(r), Some(path)) = (f.next(), f.next(), f.next()) else { continue };
        let path = if path.is_empty() {
            let _old = records.next();
            match records.next() {
                Some(new) => new.into_owned(),
                None => continue,
            }
        } else {
            path.to_string()
        };
        // `-` marks a binary file.
        counts.insert(path, (a.parse().ok(), r.parse().ok()));
    }
    counts
}

fn apply_counts(changes: &mut [FileChange], counts: &Counts) {
    for c in changes {
        if let Some((a, r)) = counts.get(&c.path) {
            c.added = *a;
            c.removed = *r;
        }
    }
}

/// Line count of an untracked regular file, or `None` for binary, oversized or unreadable ones.
fn count_untracked_lines(path: &std::path::Path) -> Option<u32> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > READ_CAP {
        return None;
    }
    let mut buf = Vec::new();
    std::fs::File::open(path).ok()?.take(READ_CAP).read_to_end(&mut buf).ok()?;
    if buf[..buf.len().min(BINARY_SNIFF)].contains(&0) {
        return None;
    }
    let newlines = buf.iter().filter(|b| **b == b'\n').count();
    let unterminated = buf.last().is_some_and(|b| *b != b'\n');
    u32::try_from(newlines + usize::from(unterminated)).ok()
}

pub fn status(loc: &RepoLocation) -> Result<Repo, Error> {
    let repo = &loc.path;
    let porcelain = |untracked: &str| git(repo, &["status", "--porcelain=v2", "-z", "--branch", untracked]);
    let mut parsed = parse_porcelain_v2(&porcelain("--untracked-files=all")?);
    let untracked_collapsed = parsed.unstaged.iter().filter(|c| c.status == 'U').count() > UNTRACKED_LIMIT;
    if untracked_collapsed {
        parsed = parse_porcelain_v2(&porcelain("--untracked-files=normal")?);
    }

    // Untracked entries have no diff, so a side with only those needs no numstat.
    // Plumbing diffs, because porcelain `git diff` refreshes and rewrites the index.
    // `diff-files` also lists stat-dirty but unchanged files; status decides which
    // paths changed, so those extra counts are never applied.
    if parsed.unstaged.iter().any(|c| c.status != 'U') {
        apply_counts(&mut parsed.unstaged, &parse_numstat(&git(repo, &["diff-files", "--numstat", "-z"])?));
    }
    if !parsed.staged.is_empty() {
        let base = if parsed.unborn { EMPTY_TREE } else { "HEAD" };
        // `--` so a file named `HEAD` can't make the revision ambiguous.
        let raw = git(repo, &["diff-index", "--cached", "-M", "--numstat", "-z", base, "--"])?;
        apply_counts(&mut parsed.staged, &parse_numstat(&raw));
    }

    for c in parsed.unstaged.iter_mut().filter(|c| c.status == 'U') {
        let path = repo.join(&c.path);
        if c.path.ends_with('/') {
            // Git lists a nested repo as one `dir/` entry. Only a collapsed directory
            // can hide one further down, and only then is the deeper walk needed.
            c.nested_repo = has_git_entry(&path) || (untracked_collapsed && contains_nested_repo(&path));
        } else if let Some(n) = count_untracked_lines(&path) {
            c.added = Some(n);
            c.removed = Some(0);
        }
    }

    let git_dir = git_dir_of(repo);
    let default_branch = default_branch_in(repo, &git_dir);

    Ok(Repo {
        path: repo.clone(),
        parent: loc.parent.clone(),
        name: repo.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        git_dir,
        branch: parsed.branch,
        detached: parsed.detached,
        unborn: parsed.unborn,
        upstream: parsed.upstream,
        ahead: parsed.ahead,
        behind: parsed.behind,
        default_branch,
        staged: parsed.staged,
        unstaged: parsed.unstaged,
        untracked_collapsed,
        error: None,
        error_detail: None,
    })
}
