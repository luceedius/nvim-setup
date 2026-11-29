//! Pure git logic for gitdeck: no Neovim or Lua dependency.

mod cmd;
mod discover;
mod history;
mod lanes;
mod mutate;
mod status;
mod workspace;

pub use cmd::Error;
pub use discover::{RepoLocation, default_branch, discover};
pub use history::{CommitRow, GraphPage, HistoryOpts, Label, LabelKind, history};
pub use lanes::{Cell, LayoutNode, Layouter, RowLayout, MAX_LANES};
pub use status::{FileChange, ParsedStatus, Repo, SubmoduleChange, parse_porcelain_v2, status};
pub use mutate::{discard, stage, unstage};
pub use workspace::{default_concurrency, load_repo, refresh_workspace};
