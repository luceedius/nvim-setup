mod common;

use common::TempRepo;
use git_core::{RepoLocation, SubmoduleChange, parse_porcelain_v2, status};

fn loc(r: &TempRepo) -> RepoLocation {
    RepoLocation { path: r.dir.clone(), parent: None }
}

const H: &str = "100644 100644 100644 aaaa bbbb";

#[test]
fn parses_branch_headers() {
    let p = parse_porcelain_v2(
        b"# branch.oid abc\0# branch.head feat\0# branch.upstream origin/feat\0# branch.ab +2 -1\0",
    );
    assert_eq!(p.branch.as_deref(), Some("feat"));
    assert_eq!(p.upstream.as_deref(), Some("origin/feat"));
    assert_eq!((p.ahead, p.behind), (2, 1));
    assert!(!p.detached && !p.unborn);
}

#[test]
fn parses_detached_and_unborn_heads() {
    let p = parse_porcelain_v2(b"# branch.oid abc\0# branch.head (detached)\0");
    assert!(p.detached && !p.unborn);
    assert_eq!(p.branch, None);

    let p = parse_porcelain_v2(b"# branch.oid (initial)\0# branch.head main\0");
    assert!(p.unborn && !p.detached);
    assert_eq!(p.branch.as_deref(), Some("main"));
}

#[test]
fn mm_entry_lands_in_both_groups() {
    let raw = format!("1 MM N... {H} both.lua\0");
    let p = parse_porcelain_v2(raw.as_bytes());
    assert_eq!(p.staged.len(), 1);
    assert_eq!(p.unstaged.len(), 1);
    assert_eq!((p.staged[0].status, p.staged[0].path.as_str()), ('M', "both.lua"));
    assert_eq!((p.unstaged[0].status, p.unstaged[0].path.as_str()), ('M', "both.lua"));
}

#[test]
fn rename_keeps_orig_path() {
    let raw = format!("2 R. N... {H} R100 new name.lua\0old.lua\0? after\0");
    let p = parse_porcelain_v2(raw.as_bytes());
    assert_eq!(p.staged.len(), 1);
    assert_eq!(p.staged[0].status, 'R');
    assert_eq!(p.staged[0].path, "new name.lua");
    assert_eq!(p.staged[0].orig_path.as_deref(), Some("old.lua"));
    // The orig path record must not be misread as an entry of its own.
    assert_eq!(p.unstaged.len(), 1);
    assert_eq!(p.unstaged[0].path, "after");
}

#[test]
fn untracked_and_unmerged() {
    let raw = "? new file.lua\0u UU N... 100644 100644 100644 100644 h1 h2 h3 clash file.lua\0";
    let p = parse_porcelain_v2(raw.as_bytes());
    assert!(p.staged.is_empty());
    assert_eq!(p.unstaged.len(), 2);
    assert_eq!((p.unstaged[0].status, p.unstaged[0].path.as_str()), ('U', "new file.lua"));
    assert_eq!((p.unstaged[1].status, p.unstaged[1].path.as_str()), ('!', "clash file.lua"));
}

#[test]
fn submodule_flags() {
    let raw = format!(
        "1 .M SC.. {H} a\01 .M S.M. {H} b\01 .M SCM. {H} c\01 .M S..U {H} d\01 .M N... {H} e\0"
    );
    let p = parse_porcelain_v2(raw.as_bytes());
    let sm: Vec<_> = p.unstaged.iter().map(|f| f.submodule.clone()).collect();
    assert_eq!(
        sm,
        vec![
            Some(SubmoduleChange::NewCommits),
            Some(SubmoduleChange::ModifiedContent),
            Some(SubmoduleChange::NewCommitsAndModifiedContent),
            Some(SubmoduleChange::ModifiedContent),
            None,
        ]
    );
    assert!(p.unstaged.iter().all(|f| f.status == 'M'));
}

#[test]
fn status_handles_spaces_unicode_and_renames() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.write("old name.txt", "one\ntwo\n");
    r.write("a b/c.rs", "x\ny\n");
    r.commit("init");
    r.git(&["mv", "old name.txt", "ünï code.txt"]);
    r.write("a b/c.rs", "x\ny\nz\nw\n");

    let repo = status(&loc(&r)).unwrap();
    assert_eq!(repo.error, None);
    assert_eq!(repo.branch.as_deref(), Some("master"));
    assert_eq!(repo.staged.len(), 1);
    let s = &repo.staged[0];
    assert_eq!((s.status, s.path.as_str()), ('R', "ünï code.txt"));
    assert_eq!(s.orig_path.as_deref(), Some("old name.txt"));
    assert_eq!((s.added, s.removed), (Some(0), Some(0)));
    assert_eq!(repo.unstaged.len(), 1);
    let u = &repo.unstaged[0];
    assert_eq!((u.status, u.path.as_str()), ('M', "a b/c.rs"));
    assert_eq!((u.added, u.removed), (Some(2), Some(0)));
}

#[test]
fn untracked_dir_and_binary_have_no_counts() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.commit("init");
    r.write("node_modules/x.js", "1\n");
    std::fs::write(r.dir.join("blob.bin"), b"ab\0cd\n").unwrap();
    r.write("three.txt", "a\nb\nc\n");
    r.write("no_newline.txt", "a\nb");
    // Over the 1 MiB read cap: no count rather than a wrong one.
    std::fs::write(r.dir.join("huge.txt"), "x\n".repeat(700_000)).unwrap();

    let repo = status(&loc(&r)).unwrap();
    let get = |p: &str| repo.unstaged.iter().find(|f| f.path == p).unwrap_or_else(|| panic!("{p}"));
    // Every untracked file is its own entry, even inside a new directory.
    let d = get("node_modules/x.js");
    assert_eq!((d.status, d.added, d.removed), ('U', Some(1), Some(0)));
    assert!(!repo.untracked_collapsed);
    assert_eq!((get("blob.bin").added, get("blob.bin").removed), (None, None));
    assert_eq!((get("three.txt").added, get("three.txt").removed), (Some(3), Some(0)));
    assert_eq!(get("no_newline.txt").added, Some(2));
    assert_eq!(get("huge.txt").added, None);
}

#[test]
fn status_of_unborn_repo_lists_untracked() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.write("f.txt", "hi\n");

    let repo = status(&loc(&r)).unwrap();
    assert!(repo.unborn);
    assert_eq!(repo.branch.as_deref(), Some("master"));
    assert_eq!(repo.error, None);
    assert_eq!(repo.unstaged.len(), 1);
    assert_eq!(repo.unstaged[0].path, "f.txt");
    assert_eq!(repo.default_branch, None);
}

#[test]
fn counts_come_from_numstat_per_group() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.write("f.txt", "1\n2\n3\n");
    r.commit("init");
    r.write("f.txt", "1\nX\nY\n3\n"); // +2 -1
    r.git(&["add", "f.txt"]);
    r.write("f.txt", "1\nX\nY\n3\nZ\n"); // +1 -0 on top of the index

    let repo = status(&loc(&r)).unwrap();
    assert_eq!((repo.staged[0].added, repo.staged[0].removed), (Some(2), Some(1)));
    assert_eq!((repo.unstaged[0].added, repo.unstaged[0].removed), (Some(1), Some(0)));
}

#[test]
fn status_never_rewrites_the_index() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.write("edited.txt", "1\n");
    r.write("touched.txt", "same\n");
    r.write("staged.txt", "1\n");
    r.commit("init");
    // Past git's racy-timestamp window, so the index entries count as clean.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    r.write("edited.txt", "1\n2\n");
    r.write("staged.txt", "1\n2\n3\n");
    r.git(&["add", "staged.txt"]);
    let index = r.dir.join(".git/index");
    let before = std::fs::metadata(&index).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    // Same content, new mtime: stat-dirty but not a change.
    r.write("touched.txt", "same\n");

    let repo = status(&loc(&r)).unwrap();

    assert_eq!(std::fs::metadata(&index).unwrap().modified().unwrap(), before, "index rewritten");
    let unstaged: Vec<_> = repo.unstaged.iter().map(|c| (c.path.as_str(), c.added, c.removed)).collect();
    assert_eq!(unstaged, [("edited.txt", Some(1), Some(0))]);
    let staged: Vec<_> = repo.staged.iter().map(|c| (c.path.as_str(), c.added, c.removed)).collect();
    assert_eq!(staged, [("staged.txt", Some(2), Some(0))]);
}

#[test]
fn staged_counts_in_an_unborn_repo() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.write("f.txt", "a\nb\n");
    r.git(&["add", "f.txt"]);

    let repo = status(&loc(&r)).unwrap();
    assert!(repo.unborn);
    assert_eq!((repo.staged[0].added, repo.staged[0].removed), (Some(2), Some(0)));
}

#[test]
fn many_untracked_files_collapse_to_directories() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.commit("init");
    std::fs::create_dir(r.dir.join("gen")).unwrap();
    for i in 0..2001 {
        std::fs::write(r.dir.join(format!("gen/{i}.txt")), "x\n").unwrap();
    }
    r.write("top.txt", "x\n");

    let repo = status(&loc(&r)).unwrap();
    assert!(repo.untracked_collapsed);
    let entries: Vec<_> = repo.unstaged.iter().map(|c| (c.path.as_str(), c.status, c.added)).collect();
    assert_eq!(entries, [("gen/", 'U', None), ("top.txt", 'U', Some(1))]);
}

#[test]
fn malformed_records_are_skipped_without_panicking() {
    // A one-character and an empty XY field, then a valid record that must still parse.
    let raw = format!("1 M N... {H} short\x001  N... {H} empty\x001 .M N... {H} ok.txt\0");
    let p = parse_porcelain_v2(raw.as_bytes());
    assert!(p.staged.is_empty());
    assert_eq!(p.unstaged.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["ok.txt"]);
}

#[test]
fn a_file_named_head_is_not_mistaken_for_the_revision() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.write("HEAD", "1\n");
    r.commit("init");
    r.write("HEAD", "1\n2\n");
    r.git(&["add", "HEAD"]);

    let repo = status(&loc(&r)).unwrap();
    assert_eq!(repo.error, None);
    let staged: Vec<_> = repo.staged.iter().map(|c| (c.path.as_str(), c.added, c.removed)).collect();
    assert_eq!(staged, [("HEAD", Some(1), Some(0))]);
    git_core::unstage(&r.dir, &["HEAD".to_string()]).unwrap();
    assert!(status(&loc(&r)).unwrap().staged.is_empty());
}

#[test]
fn untracked_nested_repos_are_marked() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.commit("init");
    TempRepo::init(&r.dir.join("inner")).write("x.txt", "x\n");
    r.write("plain.txt", "x\n");

    let repo = status(&loc(&r)).unwrap();
    let entries: Vec<_> = repo.unstaged.iter().map(|c| (c.path.as_str(), c.nested_repo)).collect();
    assert_eq!(entries, [("inner/", true), ("plain.txt", false)]);

    // Past the untracked limit a directory entry can hide a repo further down.
    TempRepo::init(&r.dir.join("vendor/lib"));
    for i in 0..2001 {
        r.write(&format!("vendor/{i}.txt"), "x\n");
    }
    r.write("gen/a.txt", "x\n");
    let repo = status(&loc(&r)).unwrap();
    assert!(repo.untracked_collapsed);
    let entries: Vec<_> = repo.unstaged.iter().map(|c| (c.path.as_str(), c.nested_repo)).collect();
    assert_eq!(entries, [("gen/", false), ("inner/", true), ("plain.txt", false), ("vendor/", true)]);
}
