//! Commit history as ready-to-render graph rows: one git pass per page, labels resolved against it.

use std::collections::HashMap;
use std::path::Path;

use crate::cmd::git;
use crate::lanes::{Cell, LayoutNode, Layouter};
use crate::Error;

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryOpts {
    /// Walk every ref instead of HEAD alone.
    pub all_branches: bool,
    pub limit: usize,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelKind {
    CheckedOut,
    Local,
    Remote,
    Tag,
    Detached,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Label {
    pub kind: LabelKind,
    pub name: String,
    /// Ahead/behind vs the upstream, drawn inside the pill when Some.
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
    /// The upstream sits at this same commit; the pill gets the 󰅠 suffix.
    pub synced_upstream: bool,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct CommitRow {
    pub hash: String,
    pub short: String,
    /// First line of the commit message.
    pub message: String,
    /// Author name, only when their email differs from the repo's `user.email`.
    pub author: Option<String>,
    /// Author time, unix seconds; age is computed in Lua.
    pub time: i64,
    pub merge: bool,
    pub lane: u8,
    pub line: u8,
    pub cells: Vec<Cell>,
    pub labels: Vec<Label>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct GraphPage {
    pub rows: Vec<CommitRow>,
    /// Lanes in use; the gutter is two cells per lane.
    pub lanes: u8,
    /// The page filled its limit, so older commits may exist.
    pub has_more: bool,
}

/// One `\x1f`-separated log record.
struct RawCommit {
    hash: String,
    short: String,
    parents: Vec<String>,
    subject: String,
    name: String,
    email: String,
    time: i64,
}

/// One for-each-ref record: everything a label needs.
struct RefInfo {
    name: String,
    upstream: String,
    track: String,
}

/// Splits `git log --format=%x1f…` output. Records are `%x1f`-prefixed and
/// newline-terminated, so they split on `\n\x1f` and a stray separator inside a
/// subject can only widen its own record.
fn parse_log(raw: &[u8]) -> Vec<RawCommit> {
    let text = String::from_utf8_lossy(raw);
    let mut out = Vec::new();
    for rec in text.split("\n\x1f") {
        let rec = rec.strip_prefix('\x1f').unwrap_or(rec);
        // Fields: hash, short, parents, subject, author name, author email, time.
        let f: Vec<&str> = rec.split('\x1f').collect();
        if f.len() < 7 {
            continue;
        }
        let Ok(time) = f[f.len() - 1].trim().parse::<i64>() else { continue };
        // A `\x1f` inside a subject widens the record; the subject owns every
        // extra middle field (the structural fields around it cannot hold one).
        let subject = if f.len() == 7 { f[3].to_string() } else { f[3..f.len() - 3].join("\x1f") };
        out.push(RawCommit {
            hash: f[0].to_string(),
            short: f[1].to_string(),
            parents: f[2].split(' ').filter(|p| !p.is_empty()).map(str::to_string).collect(),
            subject,
            name: f[f.len() - 3].to_string(),
            email: f[f.len() - 2].to_string(),
            time,
        });
    }
    out
}

/// Parses for-each-ref output into refs grouped by the commit they label. An
/// annotated tag registers under the tag object's hash *and* the commit it
/// peels to; `%(*objectname)` is empty for lightweight tags and branches.
fn parse_refs(raw: &[u8]) -> HashMap<String, Vec<RefInfo>> {
    let mut map: HashMap<String, Vec<RefInfo>> = HashMap::new();
    for line in String::from_utf8_lossy(raw).lines() {
        let f: Vec<&str> = line.split('\x1f').collect();
        // Fields: objectname, peeled objectname, refname, upstream, upstream track.
        if f.len() != 5 {
            continue;
        }
        // Never a pill: a remote's HEAD just duplicates its default branch (spec §3).
        if f[2].strip_prefix("refs/remotes/").is_some_and(|remote| remote.ends_with("/HEAD")) {
            continue;
        }
        for hash in [f[0], f[1]] {
            if hash.is_empty() {
                continue;
            }
            map.entry(hash.to_string()).or_default().push(RefInfo {
                name: f[2].to_string(),
                upstream: f[3].to_string(),
                track: f[4].to_string(),
            });
        }
    }
    map
}

/// Pill order on a row: where-am-I first, then locals, remotes, tags.
fn label_rank(kind: &LabelKind) -> u8 {
    match kind {
        LabelKind::CheckedOut => 0,
        LabelKind::Detached => 1,
        LabelKind::Local => 2,
        LabelKind::Remote => 3,
        LabelKind::Tag => 4,
    }
}

fn ref_label(info: &RefInfo, checked_out: Option<&str>) -> Option<Label> {
    let (kind, name) = if let Some(branch) = info.name.strip_prefix("refs/heads/") {
        let kind = if checked_out == Some(branch) { LabelKind::CheckedOut } else { LabelKind::Local };
        (kind, branch)
    } else if let Some(remote) = info.name.strip_prefix("refs/remotes/") {
        (LabelKind::Remote, remote)
    } else if let Some(tag) = info.name.strip_prefix("refs/tags/") {
        (LabelKind::Tag, tag)
    } else {
        return None;
    };
    let (synced_upstream, ahead, behind) = match kind {
        LabelKind::Local | LabelKind::CheckedOut => upstream_state(&info.upstream, &info.track),
        _ => (false, None, None),
    };
    Some(Label { kind, name: name.to_string(), ahead, behind, synced_upstream })
}

/// `(synced, ahead, behind)` for a local branch's upstream. An empty track is
/// git saying "in sync"; `[gone]` means the upstream ref no longer exists.
fn upstream_state(upstream: &str, track: &str) -> (bool, Option<u32>, Option<u32>) {
    if upstream.is_empty() {
        return (false, None, None);
    }
    let track = track.trim();
    if track.is_empty() {
        return (true, None, None);
    }
    let mut state = (false, None, None);
    for part in track.trim_start_matches('[').trim_end_matches(']').split(", ") {
        if let Some(n) = part.strip_prefix("ahead ") {
            state.1 = n.parse().ok();
        }
        if let Some(n) = part.strip_prefix("behind ") {
            state.2 = n.parse().ok();
        }
    }
    state
}

pub fn history(repo: &Path, opts: &HistoryOpts) -> Result<GraphPage, Error> {
    // Fails on an unborn HEAD, which `log --all` would silently survive; also
    // seeds the layouter so lane 0 stays HEAD's whatever order git walks in.
    let head = String::from_utf8_lossy(&git(repo, &["rev-parse", "--verify", "HEAD"])?).trim().to_string();
    let checked_out = git(repo, &["symbolic-ref", "-q", "HEAD"]).ok().map(|raw| {
        String::from_utf8_lossy(&raw).trim().strip_prefix("refs/heads/").unwrap_or_default().to_string()
    });
    let repo_email =
        git(repo, &["config", "--get", "user.email"]).ok().map(|raw| String::from_utf8_lossy(&raw).trim().to_string());

    let limit = opts.limit.to_string();
    let mut args = vec!["log", "--topo-order", "--parents", "-n", &limit];
    // HEAD named first so the walk starts there and lane 0 is HEAD's.
    args.extend_from_slice(if opts.all_branches { &["HEAD", "--all"] } else { &["HEAD"] });
    args.push("--format=%x1f%H%x1f%h%x1f%P%x1f%s%x1f%an%x1f%ae%x1f%at");
    let commits = parse_log(&git(repo, &args)?);
    let refs = parse_refs(&git(
        repo,
        &[
            "for-each-ref",
            "--format=%(objectname)%1f%(*objectname)%1f%(refname)%1f%(upstream)%1f%(upstream:track)",
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ],
    )?);

    let detached = (checked_out.is_none()).then(|| Label {
        kind: LabelKind::Detached,
        name: "HEAD".to_string(),
        ahead: None,
        behind: None,
        synced_upstream: false,
    });
    let mut layouter = Layouter::new(&head);
    let mut rows = Vec::with_capacity(commits.len());
    for c in &commits {
        let parents: Vec<&str> = c.parents.iter().map(String::as_str).collect();
        let layout = layouter.push(LayoutNode { hash: &c.hash, parents: &parents });
        // Spec §3: a local at its upstream's commit draws one pill — the remote
        // that is a shown local's upstream is dropped. The refs here all sit at
        // this row's commit, so an upstream on another row (ahead/behind) and an
        // unrelated remote at the same commit keep their pills.
        let mut labels: Vec<Label> = match refs.get(&c.hash) {
            Some(list) => {
                let synced: Vec<&str> = list
                    .iter()
                    .filter(|i| i.name.starts_with("refs/heads/") && i.upstream.starts_with("refs/remotes/"))
                    .map(|i| i.upstream.as_str())
                    .collect();
                list.iter()
                    .filter(|i| !synced.contains(&i.name.as_str()))
                    .filter_map(|i| ref_label(i, checked_out.as_deref()))
                    .collect()
            }
            None => Vec::new(),
        };
        if c.hash == head {
            if let Some(d) = &detached {
                labels.push(d.clone());
            }
        }
        labels.sort_by_key(|l| label_rank(&l.kind));
        let author = if repo_email.as_deref() == Some(c.email.as_str()) { None } else { Some(c.name.clone()) };
        rows.push(CommitRow {
            hash: c.hash.clone(),
            short: c.short.clone(),
            message: c.subject.clone(),
            author,
            time: c.time,
            merge: layout.merge,
            lane: layout.lane,
            line: layout.line,
            cells: layout.cells,
            labels,
        });
    }
    let has_more = rows.len() == opts.limit;
    Ok(GraphPage { rows, lanes: layouter.lanes(), has_more })
}
