use git_core::{LayoutNode, Layouter, RowLayout, MAX_LANES};

fn layout(list: &[(&str, &[&str])]) -> Vec<RowLayout> {
    let mut l = Layouter::new(list[0].0);
    list.iter()
        .map(|&(h, ps)| l.push(LayoutNode { hash: h, parents: ps }))
        .collect()
}

/// Cells joined and right-trimmed, matching the goldens' spelling.
fn draw(row: &RowLayout) -> String {
    row.cells.iter().map(|c| c.glyph.as_str()).collect::<String>().trim_end().to_owned()
}

fn drawn(list: &[(&str, &[&str])]) -> Vec<String> {
    layout(list).iter().map(draw).collect()
}

#[test]
fn linear_chain_stays_on_lane_zero() {
    let list = [("a", ["b"].as_slice()), ("b", ["c"].as_slice()), ("c", &[])];
    let rows = layout(&list);
    // Each row is exactly one lane: node plus its spacer (right-trimmed here).
    assert_eq!(rows.iter().map(draw).collect::<Vec<_>>(), ["●", "●", "●"]);
    assert!(rows.iter().all(|r| r.cells.len() == 2));
    // The whole chain is the main line: lane 0, line id 0.
    assert!(rows.iter().all(|r| (r.lane, r.line) == (0, 0) && !r.merge));
}

#[test]
fn merge_birth_then_absorb() {
    // M merges feature F (born on M's row) with A; both parents share base B.
    let list = [
        ("m", ["a", "f"].as_slice()),
        ("a", ["b"].as_slice()),
        ("f", ["b"].as_slice()),
        ("b", [].as_slice()),
    ];
    let rows = layout(&list);
    assert_eq!(drawn(&list), ["○─╮", "● │", "│ ●", "●─╯"]);
    // F's lane is born with its own line id; the node rows report it.
    assert_eq!((rows[0].lane, rows[0].line, rows[0].merge), (0, 0, true));
    assert_eq!((rows[2].lane, rows[2].line), (1, 1));
    // B's row closes F's lane with ╯ in F's line colour.
    assert_eq!((rows[3].cells[2].glyph.as_str(), rows[3].cells[2].line), ("╯", 1));
}

#[test]
fn divergent_feature_born_on_its_own_row() {
    // Same shape as the merge, but F was not pre-declared: it claims the free
    // lane when it arrives, still with no arm — the collapse waits for B.
    let list = [
        ("m", ["a"].as_slice()),
        ("a", ["b"].as_slice()),
        ("f", ["b"].as_slice()),
        ("b", [].as_slice()),
    ];
    let rows = layout(&list);
    assert_eq!(drawn(&list), ["●", "●", "│ ●", "●─╯"]);
    assert_eq!((rows[2].lane, rows[2].line), (1, 1));
    assert!(!rows[2].merge);
}

#[test]
fn octopus_birth_and_absorb_in_one_run() {
    let list = [
        ("m", ["a", "f1", "f2"].as_slice()),
        ("a", ["b"].as_slice()),
        ("f1", ["b"].as_slice()),
        ("f2", ["b"].as_slice()),
        ("b", [].as_slice()),
    ];
    let rows = layout(&list);
    // One run serves both births: lane 1 is born mid-run (┤), lane 2 ends it (╮).
    // M is a merge, so its node is hollow.
    assert_eq!(drawn(&list), ["○─┤─╮", "● │ │", "│ ● │", "│ │ ●", "●─╯─╯"]);
    assert!(rows[0].merge);
    assert_eq!(rows[2].line, 1);
    assert_eq!(rows[3].line, 2);
    // B absorbs both lanes through one run: each death draws its own ╯.
    assert_eq!((rows[4].cells[2].glyph.as_str(), rows[4].cells[2].line), ("╯", 1));
    assert_eq!((rows[4].cells[4].glyph.as_str(), rows[4].cells[4].line), ("╯", 2));
}

#[test]
fn leftward_join_into_continuing_lane() {
    // C arrives as a second child of P, already pending on lane 1: C's lane
    // dies into P's continuing lane, drawn as ├ on C's own row.
    let list = [
        ("a", ["b", "p"].as_slice()),
        ("b", ["z"].as_slice()),
        ("c", ["p"].as_slice()),
        ("z", [].as_slice()),
        ("p", [].as_slice()),
    ];
    let rows = layout(&list);
    assert_eq!(drawn(&list), ["○─╮", "● │", "│ ├─●", "● │", "  ●"]);
    // C was born at lane 2 (leftmost free) and its line id is fresh.
    assert_eq!((rows[2].lane, rows[2].line), (2, 2));
    // The join keeps P's line id on P's lane.
    assert_eq!(rows[4].line, 1);
}

#[test]
fn a_death_and_a_birth_on_one_row_draw_both_corners() {
    // Two sequential one-commit branches off the main line. m1's row both
    // absorbs x1's lane and births x2's: the birth takes the next slot out
    // instead of the one dying on this row, so the death's ╯ and the birth's
    // ╮ both draw.
    let list = [
        ("a", ["m1", "x1"].as_slice()),
        ("x1", ["m1"].as_slice()),
        ("m1", ["c", "x2"].as_slice()),
        ("x2", ["c"].as_slice()),
        ("c", [].as_slice()),
    ];
    let rows = layout(&list);
    // Both branch-off rows are merges (hollow); the base commits are not.
    assert_eq!(drawn(&list), ["○─╮", "│ ●", "○─╯─╮", "│   ●", "●───╯"]);
    // The birth row, cell by cell: the run out of the node in the main line's
    // colour, x1's death in its own, the spacer over the freed lane plain,
    // x2's birth corner in its fresh colour.
    assert_eq!(
        rows[2].cells.iter().map(|c| (c.glyph.as_str(), c.line)).collect::<Vec<_>>(),
        [("○", 0), ("─", 0), ("╯", 1), ("─", u8::MAX), ("╮", 2), (" ", u8::MAX)]
    );
    // x2 was born one lane out (lane 2) with a fresh line id.
    assert_eq!((rows[3].lane, rows[3].line), (2, 2));
    // c's row closes x2's lane with ╯ in x2's colour.
    assert_eq!((rows[4].cells[4].glyph.as_str(), rows[4].cells[4].line), ("╯", 2));
}

#[test]
fn a_seeded_head_draws_no_vertical_above_its_row() {
    // `log --topo-order HEAD --all` can emit a newer side branch before HEAD
    // itself. The seeded lane 0 paints nothing above the row where HEAD's
    // commit lands — there is nothing above it to continue — and carries the
    // line from there down.
    let list = [
        ("f", ["r"].as_slice()),
        ("h", ["a"].as_slice()),
        ("s", ["b"].as_slice()),
        ("a", ["m"].as_slice()),
        ("b", ["n"].as_slice()),
        ("m", [].as_slice()),
        ("n", [].as_slice()),
        ("r", [].as_slice()),
    ];
    let mut l = Layouter::new("h");
    let rows: Vec<RowLayout> = list
        .iter()
        .map(|&(h, ps)| l.push(LayoutNode { hash: h, parents: ps }))
        .collect();
    // The feature tip leads: it claims lane 1 and lane 0 stays blank.
    assert_eq!(
        rows.iter().map(draw).collect::<Vec<_>>(),
        ["  ●", "● │", "│ │ ●", "● │ │", "│ │ ●", "● │ │", "  │ ●", "  ●"]
    );
    assert_eq!((rows[0].lane, rows[0].line), (1, 1));
    assert_eq!((rows[0].cells[0].glyph.as_str(), rows[0].cells[0].line), (" ", u8::MAX));
    // Below HEAD's row the seeded lane keeps its vertical like any other.
    assert_eq!((rows[1].lane, rows[1].line), (0, 0));
    assert_eq!((rows[2].cells[0].glyph.as_str(), rows[2].cells[0].line), ("│", 0));
}

#[test]
fn staircase_keeps_width_lines_and_lanes_stable() {
    // Three merges, each taking one single-commit feature off the main chain:
    // the classic staircase, peaking at two lanes.
    let list = [
        ("m1", ["a2", "f1"].as_slice()),
        ("f1", ["a2"].as_slice()),
        ("a2", ["m2"].as_slice()),
        ("m2", ["a3", "f2"].as_slice()),
        ("f2", ["a3"].as_slice()),
        ("a3", ["m3"].as_slice()),
        ("m3", ["a4", "f3"].as_slice()),
        ("f3", ["a4"].as_slice()),
        ("a4", ["r"].as_slice()),
        ("r", [].as_slice()),
    ];
    let mut l = Layouter::new("m1");
    let rows: Vec<RowLayout> = list
        .iter()
        .map(|&(h, ps)| {
            let r = l.push(LayoutNode { hash: h, parents: ps });
            // Gutter width tracks the lanes in use: exactly 2 cells each.
            assert_eq!(r.cells.len(), 2 * l.lanes() as usize, "row of {h}");
            r
        })
        .collect();
    // Main line never leaves lane 0/line 0; features all sit in lane 1.
    for (i, r) in rows.iter().enumerate() {
        if i % 3 == 1 {
            assert_eq!((r.lane, r.line), (1, 1 + (i / 3) as u8), "feature row {i}");
        } else {
            assert_eq!((r.lane, r.line), (0, 0), "main row {i}");
        }
    }
    // Each feature's line id is constant from its birth row (in the ╮ cell)
    // through its own row to its absorption row (in the ╯ cell).
    for (i, &feat) in [0usize, 3, 6].iter().enumerate() {
        let line = 1 + i as u8;
        assert_eq!(rows[feat].cells[2].line, line, "birth of feature {}", i + 1);
        assert_eq!(rows[feat + 1].cells[2].line, line, "row of feature {}", i + 1);
        assert_eq!(rows[feat + 2].cells[2].line, line, "absorb of feature {}", i + 1);
    }
    assert_eq!(l.lanes(), 2);
}

#[test]
fn lanes_past_the_cap_collapse_to_one_cell() {
    let parents: Vec<String> = (1..=17).map(|i| format!("p{i:02}")).collect();
    let parents: Vec<&str> = parents.iter().map(String::as_str).collect();
    let mut l = Layouter::new("h");
    let row = l.push(LayoutNode { hash: "h", parents: &parents });
    // The node and its first 15 new parents fill 16 lanes; the run ends with
    // ╮ in the last drawn lane and one ⋯ closes the gutter.
    assert_eq!(draw(&row), "○─┤─┤─┤─┤─┤─┤─┤─┤─┤─┤─┤─┤─┤─┤─╮ ⋯");
    assert_eq!(row.cells.len(), 2 * MAX_LANES + 1);
    // The ⋯ carries the no-line id, never a branch colour.
    assert_eq!((row.cells[32].glyph.as_str(), row.cells[32].line), ("⋯", u8::MAX));
    assert_eq!((row.lane, row.line, row.merge), (0, 0, true));
    assert_eq!(l.lanes(), MAX_LANES as u8);
}
