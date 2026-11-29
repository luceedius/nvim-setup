#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

/// A throwaway repo whose git ignores the user's global/system config.
pub struct TempRepo {
    pub dir: PathBuf,
}

impl TempRepo {
    /// `dir` is created if missing; the directory is canonicalized so paths
    /// compare equal to what git reports.
    pub fn init(dir: &Path) -> TempRepo {
        std::fs::create_dir_all(dir).unwrap();
        let repo = TempRepo { dir: dir.canonicalize().unwrap() };
        repo.git(&["init", "-q"]);
        repo
    }

    pub fn write(&self, path: &str, contents: &str) {
        let p = self.dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, contents).unwrap();
    }

    pub fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(&self.dir)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("GIT_CONFIG_COUNT", "2")
            .env("GIT_CONFIG_KEY_0", "init.defaultBranch")
            .env("GIT_CONFIG_VALUE_0", "master")
            .env("GIT_CONFIG_KEY_1", "protocol.file.allow")
            .env("GIT_CONFIG_VALUE_1", "always")
            .env("GIT_AUTHOR_NAME", "T")
            .env("GIT_AUTHOR_EMAIL", "t@example.com")
            .env("GIT_COMMITTER_NAME", "T")
            .env("GIT_COMMITTER_EMAIL", "t@example.com")
            .env("GIT_AUTHOR_DATE", "2020-01-01T00:00:00Z")
            .env("GIT_COMMITTER_DATE", "2020-01-01T00:00:00Z")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Stages everything and commits (allowing an empty commit and message).
    pub fn commit(&self, msg: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "--allow-empty-message", "-m", msg]);
    }

    /// A branch named `name` at `at` (any committish), without checking it out.
    pub fn branch(&self, name: &str, at: &str) {
        self.git(&["branch", name, at]);
    }

    pub fn checkout(&self, name: &str) {
        self.git(&["checkout", "-q", name]);
    }

    /// Clones this repo into `to` (must not exist) and returns the clone.
    pub fn clone_into(&self, to: &Path) -> TempRepo {
        self.git(&["clone", "-q", self.dir.to_str().unwrap(), to.to_str().unwrap()]);
        TempRepo { dir: to.canonicalize().unwrap() }
    }
}
