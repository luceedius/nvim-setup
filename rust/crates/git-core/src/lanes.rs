//! Lane assignment for the commit graph: a pure fold over `(hash, parents)`.

/// One commit as the layouter sees it, newest first.
#[derive(Debug, Clone, Copy)]
pub struct LayoutNode<'a> {
    pub hash: &'a str,
    pub parents: &'a [&'a str],
}

/// A single gutter cell. `line` is the branch-line id the cell is drawn in
/// (0 = the main line, always yellow); u8::MAX = no line (plain glyph).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Cell {
    pub glyph: String,
    pub line: u8,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct RowLayout {
    /// Lane of the node (index, not line id).
    pub lane: u8,
    /// Branch-line id of the node's lane.
    pub line: u8,
    /// Exactly 2 per lane, left to right, for `lanes` lanes.
    pub cells: Vec<Cell>,
    /// The commit has 2+ parents.
    pub merge: bool,
}

/// Lanes drawn at once; a lane beyond this collapses into the closing `⋯`.
pub const MAX_LANES: usize = 16;

/// Marks a cell as carrying no branch line.
const NO_LINE: u8 = u8::MAX;

/// A lane slot: the hash awaited there and the line its cells draw in.
#[derive(Debug)]
struct Slot {
    tip: String,
    line: u8,
}

/// An arm leaving the node toward another lane's column.
#[derive(Debug, Clone, Copy)]
enum Kind {
    /// The lane is born here.
    Born,
    /// The lane already awaits a parent of this commit and continues.
    Join,
    /// The lane's pending hash is this commit; it dies into the node.
    Absorb,
}

#[derive(Debug, Clone, Copy)]
struct Arm {
    target: usize,
    kind: Kind,
    line: u8,
}

/// Assigns lanes to an ordered commit list. Lane 0 is seeded with `head` and
/// passes to its first parent forever: HEAD's first-parent chain keeps lane 0
/// by construction, whatever order the feed emits the rest in.
pub struct Layouter {
    /// Active lanes by index; `None` is a freed slot a later lane may reuse.
    slots: Vec<Option<Slot>>,
    next_line: u8,
    /// Whether a node has drawn in lane 0. Until the seeded head's commit
    /// arrives (an out-of-order feed can emit others first), lane 0 keeps no
    /// vertical: there is nothing above it to continue.
    lane0_met: bool,
}

impl Layouter {
    pub fn new(head: &str) -> Self {
        Layouter {
            slots: vec![Some(Slot { tip: head.to_string(), line: 0 })],
            next_line: 1,
            lane0_met: false,
        }
    }

    /// Lane positions in use so far; never exceeds `MAX_LANES`.
    pub fn lanes(&self) -> u8 {
        self.slots.len() as u8
    }

    pub fn push(&mut self, node: LayoutNode<'_>) -> RowLayout {
        let merge = node.parents.len() >= 2;
        // A hash never seeded (only possible in out-of-order feeds) lands in
        // the leftmost free slot.
        let k = self.find(node.hash).unwrap_or_else(|| self.claim(node.hash));
        let k_line = self.slots[k].as_ref().unwrap().line;
        // A node drawing in lane 0 anchors it: its vertical is real from here.
        if k == 0 {
            self.lane0_met = true;
        }

        // Lanes whose pending hash is this commit die into the node with a ╯.
        // Their slots stay taken until the parents below are routed: a birth
        // on this same row must not land in a dying lane, or its ╮ would
        // collapse into the death's ╯ — one column cannot draw both corners.
        let deaths: Vec<Arm> = self
            .slots
            .iter()
            .enumerate()
            .filter(|&(i, s)| i != k && s.as_ref().is_some_and(|l| l.tip == node.hash))
            .map(|(i, s)| Arm { target: i, kind: Kind::Absorb, line: s.as_ref().unwrap().line })
            .collect();
        let mut arms = deaths.clone();

        // Route the parents. The first parent inherits the node's lane; a
        // parent already awaited on lane 0 is deferred instead — the node's
        // lane re-targets and the collapse draws as ╯ when the parent arrives
        // (HEAD's chain keeps lane 0, and the trunk stays clean of arms). A
        // parent awaited on a side lane joins it with an arm right away; the
        // rest are born on fresh lanes.
        let mut k_tip: Option<&str> = None;
        let mut overflowed = false;
        for (i, &p) in node.parents.iter().enumerate() {
            match self.find(p) {
                Some(0) if k_tip.is_none() => k_tip = Some(p),
                Some(j) => {
                    arms.push(Arm { target: j, kind: Kind::Join, line: self.line_of(j) });
                }
                None if i == 0 => k_tip = Some(p),
                None => match self.free_slot() {
                    Some(s) => {
                        let line = self.fresh_line();
                        self.slots[s] = Some(Slot { tip: p.to_string(), line });
                        arms.push(Arm { target: s, kind: Kind::Born, line });
                    }
                    // Past the cap the birth is dropped: the ⋯ stands for it.
                    None => overflowed = true,
                },
            }
        }
        // The deaths free their lanes only now: same-row reuse is deferred one
        // slot out, so the death's ╯ and the birth's ╮ both draw.
        for &a in &deaths {
            self.slots[a.target] = None;
        }
        match k_tip {
            Some(p) => self.slots[k].as_mut().unwrap().tip = p.to_string(),
            None => self.slots[k] = None,
        }

        RowLayout { lane: k as u8, line: k_line, cells: self.render(k, k_line, &arms, overflowed, merge), merge }
    }

    fn find(&self, tip: &str) -> Option<usize> {
        self.slots.iter().position(|s| s.as_ref().is_some_and(|l| l.tip == tip))
    }

    fn line_of(&self, i: usize) -> u8 {
        self.slots[i].as_ref().map(|l| l.line).unwrap_or(NO_LINE)
    }

    /// The leftmost freed lane, else a new lane; `None` past the cap.
    fn free_slot(&mut self) -> Option<usize> {
        if let Some(i) = self.slots.iter().position(Option::is_none) {
            return Some(i);
        }
        if self.slots.len() < MAX_LANES {
            self.slots.push(None);
            Some(self.slots.len() - 1)
        } else {
            None
        }
    }

    /// Claims a lane for an unseeded hash. With every lane occupied it evicts
    /// the outermost one — reachable only once a birth was dropped at the cap,
    /// and the ⋯ edge hides the damage.
    fn claim(&mut self, tip: &str) -> usize {
        let s = self.free_slot().unwrap_or(MAX_LANES - 1);
        let line = self.fresh_line();
        self.slots[s] = Some(Slot { tip: tip.to_string(), line });
        s
    }

    /// A fresh branch-line id, cycling 1..=254: 0 stays the main line's and
    /// u8::MAX means "no line".
    fn fresh_line(&mut self) -> u8 {
        let n = self.next_line;
        self.next_line = if self.next_line >= 254 { 1 } else { self.next_line + 1 };
        n
    }

    /// Paints the row: every touched lane keeps both cells, the vertical at
    /// the even column, arms running through the spacers at the odd ones.
    fn render(&self, k: usize, k_line: u8, arms: &[Arm], overflowed: bool, merge: bool) -> Vec<Cell> {
        let width = self
            .slots
            .len()
            .max(k + 1)
            .max(arms.iter().map(|a| a.target + 1).max().unwrap_or(0));
        let mut cells = vec![Cell { glyph: " ".to_string(), line: NO_LINE }; 2 * width];
        // Lanes not involved in the row keep their vertical; a freed lane is
        // blank until a new lane claims it. Lane 0 keeps nothing before its
        // seeded head has drawn (see `lane0_met`).
        for i in 0..width {
            if self.slots[i].is_some() && (i > 0 || self.lane0_met) {
                cells[2 * i] = Cell { glyph: "│".to_string(), line: self.line_of(i) };
            }
        }

        let event_at = |s: usize| arms.iter().find(|a| a.target == s).copied();
        // Rightward run, node first: the spacer after the node opens the run,
        // each bridged lane keeps its vertical under it, the last target ends it.
        if let Some(tmax) = arms.iter().map(|a| a.target).filter(|&t| t > k).max() {
            cells[2 * k + 1] = Cell { glyph: "─".to_string(), line: k_line };
            for s in (k + 1)..tmax {
                cells[2 * s + 1] = Cell { glyph: "─".to_string(), line: self.line_of(s) };
                cells[2 * s] = match event_at(s) {
                    Some(a) => Cell { glyph: mid_run(a.kind, true).to_string(), line: a.line },
                    None if self.slots[s].is_none() => Cell { glyph: "─".to_string(), line: NO_LINE },
                    None => continue,
                };
            }
            let a = event_at(tmax).unwrap();
            cells[2 * tmax] = Cell { glyph: terminal(a.kind, true).to_string(), line: a.line };
        }
        // Leftward run, mirrored.
        if let Some(tmin) = arms.iter().map(|a| a.target).filter(|&t| t < k).min() {
            for s in tmin..k {
                cells[2 * s + 1] = Cell { glyph: "─".to_string(), line: self.line_of(s) };
                cells[2 * s] = if s == tmin {
                    let a = event_at(s).unwrap();
                    Cell { glyph: terminal(a.kind, false).to_string(), line: a.line }
                } else {
                    match event_at(s) {
                        Some(a) => Cell { glyph: mid_run(a.kind, false).to_string(), line: a.line },
                        None if self.slots[s].is_none() => Cell { glyph: "─".to_string(), line: NO_LINE },
                        None => continue,
                    }
                };
            }
        }

        // Hollow node on a merge row, per spec §3.
        let node = if merge { "○" } else { "●" };
        cells[2 * k] = Cell { glyph: node.to_string(), line: k_line };
        if overflowed {
            cells.push(Cell { glyph: "⋯".to_string(), line: NO_LINE });
        }
        cells
    }
}

/// The glyph where a run ends at its target: `from_left` is the run coming
/// from the node sitting left of the target.
fn terminal(kind: Kind, from_left: bool) -> &'static str {
    match (kind, from_left) {
        (Kind::Born, true) => "╮",
        (Kind::Born, false) => "╭",
        (Kind::Absorb, true) => "╯",
        (Kind::Absorb, false) => "╰",
        (Kind::Join, true) => "┤",
        (Kind::Join, false) => "├",
    }
}

/// The glyph where a run passes an arm short of its last target. A death ends
/// its own lane there, so it draws its corner; a birth or a join keeps
/// flowing into the run as a junction.
fn mid_run(kind: Kind, from_left: bool) -> &'static str {
    if matches!(kind, Kind::Absorb) {
        terminal(kind, from_left)
    } else if from_left {
        "┤"
    } else {
        "├"
    }
}
