mod common;

use common::TempRepo;
use git_core::{CommitRow, GraphPage, HistoryOpts, Label, LabelKind, history};

fn opts(all: bool, limit: usize) -> HistoryOpts {
    HistoryOpts { all_branches: all, limit }
}

fn page(r: &TempRepo, all: bool, limit: usize) -> GraphPage {
    history(&r.dir, &opts(all, limit)).unwrap()
}

/// The row whose message is `msg`.
fn row<'a>(p: &'a GraphPage, msg: &str) -> &'a CommitRow {
    p.rows.iter().find(|r| r.message == msg).unwrap_or_else(|| panic!("no row {msg:?}"))
}

fn kinds(r: &CommitRow) -> Vec<(LabelKind, &str)> {
    r.labels.iter().map(|l| (l.kind.clone(), l.name.as_str())).collect()
}

/// The pill named `name` on `row`, failing loudly when missing.
fn pill<'a>(r: &'a CommitRow, name: &str) -> &'a Label {
    r.labels.iter().find(|l| l.name == name).unwrap_or_else(|| panic!("no {name:?} pill on {:?}", kinds(r)))
}

#[test]
fn linear_history_lists_rows_and_page_state() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.commit("one");
    r.commit("two ünï spaces");
    r.commit("three");

    let p = page(&r, false, 10);
    assert_eq!(p.rows.len(), 3);
    assert!(!p.has_more);
    assert_eq!(p.lanes, 1);
    // Newest first: the head commit leads and keeps lane 0.
    assert_eq!(p.rows[0].message, "three");
    assert_eq!((p.rows[0].lane, p.rows[0].line), (0, 0));
    assert_eq!(p.rows[0].cells.len(), 2);
    assert_eq!(p.rows[0].cells[0].glyph, "●");
    assert_eq!(p.rows[0].short.len(), 7);
    assert_eq!(p.rows[0].hash.len(), 40);
    assert_eq!(p.rows[0].time, 1_577_836_800); // 2020-01-01, the fixture's pinned date
    assert_eq!(p.rows[1].message, "two ünï spaces");
    assert_ne!(p.rows[1].hash, p.rows[0].hash);
}

#[test]
fn limit_is_respected_and_sets_has_more() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.commit("one");
    r.commit("two");
    r.commit("three");

    let p = page(&r, false, 2);
    assert_eq!(p.rows.len(), 2);
    assert!(p.has_more);
    assert_eq!(p.rows[0].message, "three");
}

#[test]
fn all_branches_adds_other_branches_and_their_labels() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.commit("base");
    r.branch("feature", "HEAD");
    r.checkout("feature");
    r.commit("feat work");
    r.checkout("master");
    r.commit("main work");

    let all = page(&r, true, 10);
    assert_eq!(kinds(row(&all, "feat work")), [(LabelKind::Local, "feature")]);
    // HEAD's own chain keeps lane 0 even with another tip in the walk.
    assert_eq!(row(&all, "main work").lane, 0);
    assert_eq!(all.lanes, 2);

    let branch_only = page(&r, false, 10);
    assert!(branch_only.rows.iter().all(|r| r.message != "feat work"));
}

#[test]
fn a_newer_side_branch_leaves_no_lane_zero_vertical_above_head() {
    // HEAD sits at the shared base here, so --all walks the feature's newer
    // commit first: its row is above HEAD's, and lane 0 must stay blank —
    // the seeded main line has nothing above to continue.
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.commit("base");
    r.branch("feature", "HEAD");
    r.checkout("feature");
    r.commit("feat work");
    r.checkout("master");

    let p = page(&r, true, 10);
    assert_eq!(p.rows[0].message, "feat work");
    // No lane-0 vertical above HEAD's row; the feature claims lane 1.
    assert_eq!((p.rows[0].cells[0].glyph.as_str(), p.rows[0].cells[0].line), (" ", u8::MAX));
    assert_eq!((p.rows[0].lane, p.rows[0].line), (1, 1));
    // HEAD keeps lane 0 once its own row draws.
    assert_eq!((row(&p, "base").lane, row(&p, "base").line), (0, 0));
}

#[test]
fn checked_out_label_follows_head() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.commit("base");
    r.branch("feature", "HEAD");

    let p = page(&r, false, 10);
    // feature sits at the same commit, so it shows as a local pill next to master.
    assert_eq!(kinds(&p.rows[0]), [(LabelKind::CheckedOut, "master"), (LabelKind::Local, "feature")]);

    r.checkout("feature");
    let p = page(&r, false, 10);
    // Same commit; the pill follows the symref, the other branch stays local.
    assert_eq!(
        kinds(&p.rows[0]),
        [(LabelKind::CheckedOut, "feature"), (LabelKind::Local, "master")]
    );
}

#[test]
fn remote_refs_get_labels_and_remote_heads_are_skipped() {
    let tmp = tempfile::tempdir().unwrap();
    let a = TempRepo::init(&tmp.path().join("origin"));
    a.commit("base");
    let r = a.clone_into(&tmp.path().join("work"));
    r.commit("local work");
    // A second remote as `set-head` would leave it after a fetch.
    let base = r.git(&["rev-parse", "master~1"]);
    r.git(&["update-ref", "refs/remotes/upstream/master", base.trim()]);
    r.git(&["update-ref", "refs/remotes/upstream/HEAD", base.trim()]);

    let p = page(&r, false, 10);
    // Every remote's HEAD is skipped; only the branches become pills.
    assert_eq!(
        kinds(row(&p, "base")),
        [(LabelKind::Remote, "origin/master"), (LabelKind::Remote, "upstream/master")]
    );
    assert!(p.rows.iter().all(|r| r.labels.iter().all(|l| !l.name.ends_with("/HEAD"))));
}

#[test]
fn tags_are_labeled() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.commit("tagged");
    r.git(&["tag", "v1"]);
    // An annotated tag points at a tag object; its pill must still reach the commit.
    r.git(&["tag", "-a", "v2", "-m", "annotated"]);
    r.commit("after");

    let p = page(&r, false, 10);
    assert_eq!(kinds(row(&p, "tagged")), [(LabelKind::Tag, "v1"), (LabelKind::Tag, "v2")]);
    // The head row only carries the checked-out branch, no tag.
    assert_eq!(kinds(row(&p, "after")), [(LabelKind::CheckedOut, "master")]);
}

#[test]
fn upstream_sync_ahead_and_behind_are_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let a = TempRepo::init(&tmp.path().join("origin"));
    a.commit("base");
    let r = a.clone_into(&tmp.path().join("work"));
    r.branch("feature", "HEAD");
    r.checkout("feature");
    r.commit("feat");
    r.git(&["push", "-q", "-u", "origin", "feature"]);

    // Pushed: the checked-out pill merges its upstream in sync.
    let p = page(&r, false, 10);
    let l = pill(row(&p, "feat"), "feature");
    assert_eq!(l.kind, LabelKind::CheckedOut);
    assert!(l.synced_upstream);
    assert_eq!((l.ahead, l.behind), (None, None));

    // One commit ahead of the pushed state.
    r.commit("more");
    let p = page(&r, false, 10);
    let l = pill(row(&p, "more"), "feature");
    assert!(!l.synced_upstream);
    assert_eq!((l.ahead, l.behind), (Some(1), None));

    // Rewound behind the now-pushed state.
    r.git(&["push", "-q", "origin", "feature"]);
    r.git(&["reset", "-q", "--hard", "HEAD~1"]);
    let p = page(&r, false, 10);
    let l = pill(row(&p, "feat"), "feature");
    assert_eq!((l.ahead, l.behind), (None, Some(1)));
}

#[test]
fn a_synced_upstream_draws_one_pill_but_a_second_remote_stays() {
    let tmp = tempfile::tempdir().unwrap();
    let a = TempRepo::init(&tmp.path().join("origin"));
    a.commit("hub");
    let r = a.clone_into(&tmp.path().join("work"));
    r.branch("feature", "HEAD");
    r.checkout("feature");
    r.commit("feat");
    r.git(&["push", "-q", "-u", "origin", "feature"]);
    // A second remote mirroring the same commit carries information of its own.
    let tip = r.git(&["rev-parse", "HEAD"]);
    r.git(&["update-ref", "refs/remotes/mirror/feature", tip.trim()]);

    // The pushed upstream folds into the local pill; the unrelated remote stays.
    let p = page(&r, false, 10);
    assert_eq!(
        kinds(row(&p, "feat")),
        [(LabelKind::CheckedOut, "feature"), (LabelKind::Remote, "mirror/feature")]
    );

    // Ahead of the upstream, the tips differ: the tip row keeps its pill and the
    // upstream row keeps both remotes — suppression never crosses rows.
    r.commit("ahead of origin");
    let p = page(&r, false, 10);
    assert_eq!(kinds(row(&p, "ahead of origin")), [(LabelKind::CheckedOut, "feature")]);
    assert_eq!(
        kinds(row(&p, "feat")),
        [(LabelKind::Remote, "mirror/feature"), (LabelKind::Remote, "origin/feature")]
    );
}

#[test]
fn detached_head_gets_a_head_pill_and_no_checked_out() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.commit("one");
    r.branch("keep", "HEAD");
    r.commit("two");
    r.git(&["checkout", "-q", "--detach", "HEAD"]);

    let p = page(&r, false, 10);
    // master sits at the detached commit: HEAD pill first, no branch is checked out.
    assert_eq!(kinds(&p.rows[0]), [(LabelKind::Detached, "HEAD"), (LabelKind::Local, "master")]);
    assert!(p.rows.iter().all(|r| r.labels.iter().all(|l| l.kind != LabelKind::CheckedOut)));
}

#[test]
fn pill_order_is_checked_out_local_remote_tag() {
    let tmp = tempfile::tempdir().unwrap();
    let a = TempRepo::init(&tmp.path().join("origin"));
    a.commit("hub");
    let r = a.clone_into(&tmp.path().join("work"));
    r.branch("wip", "HEAD");
    r.git(&["tag", "v1"]);
    // origin/master is the checked-out master's own upstream (one pill), so the
    // remote leg of the order is a second remote at the same commit.
    let hub = r.git(&["rev-parse", "HEAD"]);
    r.git(&["update-ref", "refs/remotes/mirror/master", hub.trim()]);

    let p = page(&r, false, 10);
    assert_eq!(
        kinds(row(&p, "hub")),
        [
            (LabelKind::CheckedOut, "master"),
            (LabelKind::Local, "wip"),
            (LabelKind::Remote, "mirror/master"),
            (LabelKind::Tag, "v1"),
        ]
    );
}

#[test]
fn author_appears_only_when_the_email_differs() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.commit("one");

    // No repo user.email: every commit shows its author.
    assert_eq!(page(&r, false, 10).rows[0].author.as_deref(), Some("T"));

    r.git(&["config", "user.email", "t@example.com"]);
    assert_eq!(page(&r, false, 10).rows[0].author, None);

    r.git(&["config", "user.email", "other@example.com"]);
    assert_eq!(page(&r, false, 10).rows[0].author.as_deref(), Some("T"));
}

#[test]
fn merge_rows_are_hollow_and_widen_the_gutter() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.commit("base");
    r.branch("side", "HEAD");
    r.commit("main line");
    r.checkout("side");
    r.commit("side work");
    r.checkout("master");
    r.git(&["merge", "-q", "--no-ff", "-m", "merge side", "side"]);

    let p = page(&r, false, 10);
    let m = row(&p, "merge side");
    assert!(m.merge);
    assert_eq!(m.cells[0].glyph, "○");
    assert_eq!(p.lanes, 2);
    assert_eq!(m.cells.len(), 2 * p.lanes as usize);
    assert_eq!(row(&p, "side work").lane, 1);
}

#[test]
fn unborn_repos_are_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.write("f.txt", "x\n");
    assert!(history(&r.dir, &opts(false, 10)).is_err());
    assert!(history(&r.dir, &opts(true, 10)).is_err());
}

#[test]
fn odd_subjects_survive_the_record_format() {
    let tmp = tempfile::tempdir().unwrap();
    let r = TempRepo::init(tmp.path());
    r.commit("");
    r.commit("tabbed\tsubject");
    r.commit("unit separator \x1f inside");

    let p = page(&r, false, 10);
    assert_eq!(p.rows.len(), 3);
    assert_eq!(p.rows[2].message, "");
    assert_eq!(row(&p, "unit separator \x1f inside").message, "unit separator \x1f inside");
}
