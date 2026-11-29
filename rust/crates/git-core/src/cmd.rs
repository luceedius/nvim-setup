use std::path::Path;
use std::process::Command;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("git {args}: {stderr}")]
    Git { args: String, stderr: String },
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("path escapes repository: {0}")]
    PathEscape(String),
    #[error("remove {path}: {source}")]
    Remove { path: String, source: std::io::Error },
    #[error("refusing to delete nested repository: {0}")]
    NestedRepo(String),
}

impl Error {
    /// One line for the UI: git's own first stderr line rather than the command that failed.
    pub fn summary(&self) -> String {
        let text = match self {
            Error::Git { stderr, .. } if !stderr.is_empty() => stderr.clone(),
            other => other.to_string(),
        };
        text.lines().next().unwrap_or_default().to_string()
    }
}

/// Runs git in `repo` and returns stdout. `GIT_OPTIONAL_LOCKS=0` keeps read-only
/// calls from taking the index lock and fighting the user's own git.
///
/// Git never searches above `repo`: a repo with a broken `.git` would otherwise
/// silently resolve to the enclosing repository and report (or mutate) that one.
pub(crate) fn git(repo: &Path, args: &[&str]) -> Result<Vec<u8>, Error> {
    run(repo, args, true)
}

/// Like [`git`] but lets git search upward, for locating the repo enclosing a plain directory.
pub(crate) fn git_search_up(dir: &Path, args: &[&str]) -> Result<Vec<u8>, Error> {
    run(dir, args, false)
}

/// Variables that redirect git to another repository or index. nvim inherits
/// them when it runs as git's editor (`git commit -a` sets `GIT_INDEX_FILE`).
const REPO_ENV: [&str; 9] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_PREFIX",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_CEILING_DIRECTORIES",
];

fn run(repo: &Path, args: &[&str], bounded: bool) -> Result<Vec<u8>, Error> {
    let mut cmd = Command::new("git");
    for var in REPO_ENV {
        cmd.env_remove(var);
    }
    if bounded {
        if let Some(parent) = repo.canonicalize().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
            cmd.env("GIT_CEILING_DIRECTORIES", parent);
        }
    }
    let out = cmd
        .arg("-C")
        .arg(repo)
        // Paths come from status rows: `[id]` or `:memo` must never act as a glob or magic.
        .arg("--literal-pathspecs")
        .args(["-c", "core.quotepath=off"])
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("LC_ALL", "C")
        .output()?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(Error::Git {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        })
    }
}
