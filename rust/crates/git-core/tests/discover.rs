mod common;

use common::TempRepo;
use git_core::{RepoLocation, default_branch, discover};
use std::path::Path;

fn loc(path: &Path, parent: Option<&Path>) -> RepoLocation {
    RepoLocation { path: path.to_path_buf(), parent: parent.map(Path::to_path_buf) }
}

fn repo_with_commit(dir: &Path) -> TempRepo {
    let r = TempRepo::init(dir);
    r.write("f", "1");
    r.commit("init");
    r
}

#[test]
fn discovers_root_children_and_nested_submodules() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();

    // Build bottom-up: y into x, then x into A (with y initialized recursively).
    let y = repo_with_commit(&root.join("src/y"));
    let x = repo_with_commit(&root.join("src/x"));
    x.git(&["submodule", "add", "-q", y.dir.to_str().unwrap(), "y"]);
    x.commit("add y");
    let a = repo_with_commit(&root.join("A"));
    a.git(&["submodule", "add", "-q", x.dir.to_str().unwrap(), "libs/x"]);
    a.git(&["submodule", "update", "--init", "--recursive", "-q"]);
    a.commit("add x");
    repo_with_commit(&root.join("b"));
    std::fs::create_dir(root.join("notrepo")).unwrap();
    // "src" holds the submodule sources; it is a plain dir whose children are not scanned.

    let a_path = root.join("A");
    let x_path = a_path.join("libs/x");
    assert_eq!(
        discover(&root),
        vec![
            loc(&a_path, None),
            loc(&x_path, Some(&a_path)),
            loc(&x_path.join("y"), Some(&x_path)),
            loc(&root.join("b"), None),
        ]
    );
}

#[test]
fn root_that_is_a_repo_is_listed_first_level() {
    let tmp = tempfile::tempdir().unwrap();
    let root = repo_with_commit(tmp.path());
    repo_with_commit(&root.dir.join("c"));
    assert_eq!(
        discover(&root.dir),
        vec![loc(&root.dir, None), loc(&root.dir.join("c"), None)]
    );
}

#[test]
fn uninitialized_submodule_is_skipped() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let a = repo_with_commit(&root.join("A"));
    a.git(&["config", "-f", ".gitmodules", "submodule.z.path", "libs/z"]);
    a.git(&["config", "-f", ".gitmodules", "submodule.z.url", "./nowhere"]);
    a.commit("declare z");
    assert_eq!(discover(&root), vec![loc(&root.join("A"), None)]);
}

#[test]
fn default_branch_prefers_origin_head() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let origin = TempRepo::init(&root.join("origin"));
    origin.git(&["checkout", "-q", "-b", "trunk"]);
    origin.write("f", "1");
    origin.commit("init");

    let clone = TempRepo::init(&root.join("clone"));
    clone.git(&["remote", "add", "origin", origin.dir.to_str().unwrap()]);
    clone.git(&["fetch", "-q", "origin"]);
    clone.git(&["remote", "set-head", "origin", "trunk"]);
    clone.git(&["checkout", "-q", "-b", "feat", "origin/trunk"]);
    clone.git(&["branch", "-q", "main"]);

    // origin/HEAD wins over the local `main` name fallback.
    assert_eq!(default_branch(&clone.dir), Some("trunk".to_string()));
}

#[test]
fn default_branch_falls_back_to_names_without_remote() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.git(&["checkout", "-q", "-b", "feat"]);
    r.write("f", "1");
    r.commit("init");
    assert_eq!(default_branch(&r.dir), None);
    r.git(&["branch", "-q", "dev"]);
    assert_eq!(default_branch(&r.dir), Some("dev".to_string()));
    r.git(&["branch", "-q", "master"]);
    assert_eq!(default_branch(&r.dir), Some("master".to_string()));
}

#[test]
fn submodule_that_is_a_direct_child_of_a_repo_root_is_listed_once() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let src = repo_with_commit(&base.join("src"));
    let root = repo_with_commit(&base.join("root"));
    root.git(&["submodule", "add", "-q", src.dir.to_str().unwrap(), "sub"]);
    root.commit("add sub");
    assert_eq!(
        discover(&root.dir),
        vec![loc(&root.dir, None), loc(&root.dir.join("sub"), Some(&root.dir))]
    );
}
