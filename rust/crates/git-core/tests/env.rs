//! Its own test binary: it sets process-wide git variables, which would leak
//! into the fixtures of tests running beside it.

mod common;

use common::TempRepo;
use git_core::{RepoLocation, stage, status};

/// nvim running as `git commit -a`'s editor inherits these, all pointing at the
/// repo being committed.
#[test]
fn inherited_git_environment_is_ignored() {
    let root = tempfile::tempdir().unwrap();
    let alpha = TempRepo::init(&root.path().join("alpha"));
    alpha.write("tracked.txt", "x\n");
    alpha.commit("init");
    alpha.write("untracked.txt", "x\n");
    let other = TempRepo::init(&root.path().join("other"));
    other.write("o.txt", "x\n");
    other.commit("init");

    let other_git = other.dir.join(".git");
    let vars = [
        ("GIT_DIR", other_git.clone()),
        ("GIT_WORK_TREE", other.dir.clone()),
        ("GIT_INDEX_FILE", other_git.join("index")),
        ("GIT_PREFIX", "sub/".into()),
        ("GIT_COMMON_DIR", other_git.clone()),
        ("GIT_OBJECT_DIRECTORY", other_git.join("objects")),
    ];
    // SAFETY: the only test in this binary, and no other thread reads the environment.
    unsafe {
        for (k, v) in &vars {
            std::env::set_var(k, v);
        }
    }
    let loc = RepoLocation { path: alpha.dir.clone(), parent: None };
    let before = status(&loc);
    let staged = stage(&alpha.dir, &["untracked.txt".to_string()]);
    let after = status(&loc);
    unsafe {
        for (k, _) in &vars {
            std::env::remove_var(k);
        }
    }

    let before = before.expect("status of alpha");
    assert_eq!(before.unstaged.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["untracked.txt"]);
    staged.expect("stage in alpha");
    assert_eq!(after.unwrap().staged.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["untracked.txt"]);
    assert_eq!(alpha.git(&["diff", "--cached", "--name-only"]), "untracked.txt\n");
    assert_eq!(other.git(&["ls-files"]), "o.txt\n", "other repo's index untouched");
}
