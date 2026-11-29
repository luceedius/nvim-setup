mod common;

use common::TempRepo;
use git_core::{Error, RepoLocation, discard, refresh_workspace, stage, status, unstage};

fn loc(r: &TempRepo) -> RepoLocation {
    RepoLocation { path: r.dir.clone(), parent: None }
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|p| p.to_string()).collect()
}

fn paths(changes: &[git_core::FileChange]) -> Vec<&str> {
    changes.iter().map(|c| c.path.as_str()).collect()
}

fn sorted(mut v: Vec<&str>) -> Vec<&str> {
    v.sort();
    v
}

#[test]
fn refresh_isolates_a_broken_repo() {
    let root = tempfile::tempdir().unwrap();
    let mut repos = Vec::new();
    for name in ["a", "b", "c"] {
        let r = TempRepo::init(&root.path().join(name));
        r.write("f.txt", "1\n");
        r.commit("init");
        r.write("f.txt", "2\n");
        repos.push(r);
    }
    std::fs::remove_file(repos[1].dir.join(".git/HEAD")).unwrap();

    let out = refresh_workspace(&root.path().canonicalize().unwrap(), 8, &|| false);

    assert_eq!(out.len(), 3);
    assert_eq!(out.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
    // The row shows git's own message; the command line is kept for on-demand detail.
    let error = out[1].error.as_deref().unwrap();
    assert!(error.starts_with("fatal: ") && !error.contains('\n'), "{error:?}");
    let detail = out[1].error_detail.as_deref().unwrap();
    assert!(detail.starts_with("git status ") && detail.contains(error), "{detail:?}");
    assert!(out[1].staged.is_empty() && out[1].unstaged.is_empty());
    assert_eq!(out[1].git_dir, repos[1].dir.join(".git"));
    for i in [0, 2] {
        assert!(out[i].error.is_none());
        assert_eq!(paths(&out[i].unstaged), ["f.txt"]);
    }
}

#[test]
fn stage_unstage_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let r = TempRepo::init(dir.path());
    r.write("gone.txt", "x\n");
    r.commit("init");
    r.write("a b.txt", "hi\n");
    std::fs::remove_file(r.dir.join("gone.txt")).unwrap();

    stage(&r.dir, &s(&["a b.txt", "gone.txt"])).unwrap();
    let st = status(&loc(&r)).unwrap();
    assert_eq!(sorted(paths(&st.staged)), ["a b.txt", "gone.txt"]);
    let gone = st.staged.iter().find(|c| c.path == "gone.txt").unwrap();
    assert_eq!(gone.status, 'D');
    assert!(st.unstaged.is_empty());

    unstage(&r.dir, &s(&["a b.txt", "gone.txt"])).unwrap();
    let st = status(&loc(&r)).unwrap();
    assert!(st.staged.is_empty());
    assert_eq!(sorted(paths(&st.unstaged)), ["a b.txt", "gone.txt"]);
}

#[test]
fn unstage_in_unborn_repo() {
    let dir = tempfile::tempdir().unwrap();
    let r = TempRepo::init(dir.path());
    r.write("new.txt", "hi\n");
    stage(&r.dir, &s(&["new.txt"])).unwrap();
    assert_eq!(paths(&status(&loc(&r)).unwrap().staged), ["new.txt"]);

    unstage(&r.dir, &s(&["new.txt"])).unwrap();
    let st = status(&loc(&r)).unwrap();
    assert!(st.staged.is_empty());
    assert_eq!(st.unstaged[0].status, 'U');
}

#[test]
fn discard_restores_tracked_and_deletes_untracked() {
    let dir = tempfile::tempdir().unwrap();
    let r = TempRepo::init(dir.path());
    r.write("t.txt", "index\n");
    r.commit("init");
    // The index holds "staged"; the worktree edit on top must be reverted to it, not to HEAD.
    r.write("t.txt", "staged\n");
    r.git(&["add", "t.txt"]);
    r.write("t.txt", "worktree\n");
    r.write("u.txt", "x\n");
    r.write("d/inner.txt", "x\n");

    discard(&r.dir, &s(&["t.txt"]), &s(&["u.txt", "d/"])).unwrap();

    assert_eq!(std::fs::read_to_string(r.dir.join("t.txt")).unwrap(), "staged\n");
    assert!(!r.dir.join("u.txt").exists());
    assert!(!r.dir.join("d").exists());
    assert_eq!(paths(&status(&loc(&r)).unwrap().staged), ["t.txt"]);
}

#[test]
fn discard_refuses_paths_outside_repo() {
    let outer = tempfile::tempdir().unwrap();
    let r = TempRepo::init(&outer.path().join("repo"));
    let outside = outer.path().join("outside.txt");
    std::fs::write(&outside, "keep").unwrap();
    r.write("ok.txt", "x\n");

    for bad in ["../outside.txt", "outside.txt/../../outside.txt", "", ".GIT", ".git", "sub/.Git/x"] {
        let err = discard(&r.dir, &[], &s(&["ok.txt", bad])).unwrap_err();
        assert!(matches!(err, Error::PathEscape(_)), "{bad:?} gave {err:?}");
    }
    std::os::unix::fs::symlink(".git", r.dir.join("l")).unwrap();
    let err = discard(&r.dir, &[], &s(&["l/HEAD"])).unwrap_err();
    assert!(matches!(err, Error::PathEscape(_)), "{err:?}");
    assert!(r.dir.join(".git/HEAD").exists());
    let abs = outside.to_string_lossy().into_owned();
    assert!(matches!(discard(&r.dir, &[], &[abs]), Err(Error::PathEscape(_))));

    assert!(outside.exists());
    // Validation precedes deletion: the valid sibling survives a rejected batch.
    assert!(r.dir.join("ok.txt").exists());
    assert!(r.dir.join(".git").exists());
}

#[test]
fn discard_removes_untracked_symlink_not_its_target() {
    let outer = tempfile::tempdir().unwrap();
    let r = TempRepo::init(&outer.path().join("repo"));
    let target = outer.path().join("target");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("precious.txt"), "keep").unwrap();
    std::os::unix::fs::symlink(&target, r.dir.join("link")).unwrap();

    discard(&r.dir, &[], &s(&["link"])).unwrap();

    assert!(std::fs::symlink_metadata(r.dir.join("link")).is_err());
    assert!(target.join("precious.txt").exists());
}

#[test]
fn empty_path_lists_do_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let r = TempRepo::init(dir.path());
    r.write("a.txt", "x\n");
    r.commit("init");
    r.write("a.txt", "y\n");
    r.write("b.txt", "z\n");

    stage(&r.dir, &[]).unwrap();
    unstage(&r.dir, &[]).unwrap();
    discard(&r.dir, &[], &[]).unwrap();

    let st = status(&loc(&r)).unwrap();
    assert!(st.staged.is_empty());
    assert_eq!(paths(&st.unstaged), ["a.txt", "b.txt"]);
    assert_eq!(std::fs::read_to_string(r.dir.join("a.txt")).unwrap(), "y\n");
}

#[test]
fn stage_reports_index_lock() {
    let dir = tempfile::tempdir().unwrap();
    let r = TempRepo::init(dir.path());
    r.write("a.txt", "x\n");
    std::fs::write(r.dir.join(".git/index.lock"), "").unwrap();

    let err = stage(&r.dir, &s(&["a.txt"])).unwrap_err();
    assert!(err.to_string().contains("index.lock"), "{err}");
}

#[test]
fn discard_refuses_to_delete_a_nested_repo() {
    let dir = tempfile::tempdir().unwrap();
    let r = TempRepo::init(dir.path());
    let nested = TempRepo::init(&r.dir.join("vendor/lib"));
    nested.write("a.txt", "x\n");
    r.write("plain.txt", "x\n");

    let err = discard(&r.dir, &[], &s(&["plain.txt", "vendor/"])).unwrap_err();

    assert!(matches!(err, Error::NestedRepo(_)), "{err:?}");
    assert!(err.to_string().contains("vendor"));
    assert!(nested.dir.join(".git").exists() && nested.dir.join("a.txt").exists());
    assert!(r.dir.join("plain.txt").exists());
}

#[test]
fn broken_repo_inside_another_does_not_fall_through_to_the_parent() {
    let dir = tempfile::tempdir().unwrap();
    let outer = TempRepo::init(dir.path());
    outer.write("outer.txt", "x\n");
    outer.commit("init");
    outer.write("outer.txt", "changed\n");
    let inner = TempRepo::init(&outer.dir.join("inner"));
    std::fs::remove_file(inner.dir.join(".git/HEAD")).unwrap();
    inner.write("new.txt", "x\n");

    let repo = git_core::load_repo(&loc(&inner));
    assert!(repo.error.is_some());
    assert!(repo.unstaged.is_empty());

    assert!(stage(&inner.dir, &s(&["new.txt"])).is_err());
    assert!(outer.git(&["diff", "--cached", "--name-only"]).is_empty());
}

#[test]
fn refresh_stops_when_cancelled() {
    let root = tempfile::tempdir().unwrap();
    TempRepo::init(&root.path().join("a"));
    assert!(refresh_workspace(&root.path().canonicalize().unwrap(), 2, &|| true).is_empty());
}

#[test]
fn discard_refuses_routes_through_a_nested_repo() {
    let dir = tempfile::tempdir().unwrap();
    let r = TempRepo::init(dir.path());
    let nested = TempRepo::init(&r.dir.join("vendor/lib"));
    nested.write("x", "keep\n");
    std::os::unix::fs::symlink("vendor/lib", r.dir.join("l2")).unwrap();

    let err = discard(&r.dir, &[], &s(&["l2/x"])).unwrap_err();

    assert!(matches!(err, Error::NestedRepo(_)), "{err:?}");
    assert!(nested.dir.join("x").exists());
}

/// Names that git would read as pathspec magic or globs, each next to the
/// sibling that the magic reading would match instead.
fn glob_bait_repo(dir: &std::path::Path) -> TempRepo {
    let r = TempRepo::init(dir);
    for p in ["app/[id]/page.tsx", "app/i/page.tsx", "[ab].txt", "a.txt", "b.txt", "memo.txt", "-rf"] {
        r.write(p, "base\n");
    }
    r.commit("init");
    for p in ["app/[id]/page.tsx", "app/i/page.tsx", "[ab].txt", "a.txt", "b.txt", "memo.txt", "-rf"] {
        r.write(p, "edited\n");
    }
    r.write(":memo.txt", "new\n");
    r
}

const BAIT: [&str; 4] = ["app/[id]/page.tsx", "[ab].txt", ":memo.txt", "-rf"];

#[test]
fn stage_takes_paths_literally() {
    for target in BAIT {
        let dir = tempfile::tempdir().unwrap();
        let r = glob_bait_repo(dir.path());
        stage(&r.dir, &s(&[target])).unwrap();
        assert_eq!(paths(&status(&loc(&r)).unwrap().staged), [target], "staging {target:?}");
    }
}

#[test]
fn unstage_takes_paths_literally() {
    for target in BAIT {
        let dir = tempfile::tempdir().unwrap();
        let r = glob_bait_repo(dir.path());
        r.git(&["add", "-A"]);
        unstage(&r.dir, &s(&[target])).unwrap();
        let st = status(&loc(&r)).unwrap();
        assert!(!paths(&st.staged).contains(&target), "{target:?} still staged");
        assert_eq!(st.staged.len(), 7, "unstaging {target:?} touched others: {:?}", paths(&st.staged));
    }
}

#[test]
fn discard_takes_paths_literally() {
    for target in ["app/[id]/page.tsx", "[ab].txt", "-rf"] {
        let dir = tempfile::tempdir().unwrap();
        let r = glob_bait_repo(dir.path());
        discard(&r.dir, &s(&[target]), &[]).unwrap();
        assert_eq!(std::fs::read_to_string(r.dir.join(target)).unwrap(), "base\n", "{target:?} reverted");
        for other in ["app/i/page.tsx", "a.txt", "b.txt", "memo.txt"] {
            assert_eq!(std::fs::read_to_string(r.dir.join(other)).unwrap(), "edited\n", "discarding {target:?} hit {other:?}");
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let r = glob_bait_repo(dir.path());
    discard(&r.dir, &[], &s(&[":memo.txt"])).unwrap();
    assert!(!r.dir.join(":memo.txt").exists());
    assert_eq!(std::fs::read_to_string(r.dir.join("memo.txt")).unwrap(), "edited\n");
}

#[test]
fn discarding_an_untracked_directory_keeps_ignored_files() {
    let dir = tempfile::tempdir().unwrap();
    let r = TempRepo::init(dir.path());
    r.write(".gitignore", ".env\n");
    r.commit("init");
    r.write("d/a.txt", "x\n");
    r.write("d/sub/b.txt", "x\n");
    r.write("d/.env", "SECRET=1\n");

    // A collapsed directory entry, as status reports it past the untracked limit.
    discard(&r.dir, &[], &s(&["d/"])).unwrap();

    assert!(!r.dir.join("d/a.txt").exists() && !r.dir.join("d/sub").exists());
    assert_eq!(std::fs::read_to_string(r.dir.join("d/.env")).unwrap(), "SECRET=1\n");
}
