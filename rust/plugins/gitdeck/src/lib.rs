use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use git_core::{HistoryOpts, RepoLocation, default_concurrency, discard, history, load_repo, refresh_workspace, stage, unstage};
use mlua::{Lua, LuaSerdeExt, Table, Value};
use nvim_bridge::Bridge;

static BRIDGE: OnceLock<Arc<Bridge>> = OnceLock::new();

fn bridge() -> mlua::Result<Arc<Bridge>> {
    if let Some(b) = BRIDGE.get() {
        return Ok(b.clone());
    }
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).min(8);
    let b = Bridge::new(threads).map_err(mlua::Error::external)?;
    Ok(BRIDGE.get_or_init(|| b).clone())
}

#[mlua::lua_module]
fn gitdeck_native(lua: &Lua) -> mlua::Result<Table> {
    let exports = lua.create_table()?;
    let bridge = bridge()?;
    nvim_bridge::export(lua, bridge.clone(), &exports)?;

    // Test hook: sleeps on a worker, then completes with `value`.
    let b = bridge.clone();
    exports.set(
        "ping",
        lua.create_function(move |lua, (ms, value): (u64, Value)| {
            let value: serde_json::Value = lua.from_value(value)?;
            Ok(b.spawn(None, move |_| {
                std::thread::sleep(Duration::from_millis(ms));
                Ok(value)
            }))
        })?,
    )?;

    let b = bridge.clone();
    exports.set(
        "workspace",
        lua.create_function(move |_, root: String| {
            Ok(b.spawn(Some("workspace".into()), move |token| {
                Ok(refresh_workspace(&PathBuf::from(root), default_concurrency(), &|| token.is_cancelled()))
            }))
        })?,
    )?;

    let b = bridge.clone();
    exports.set(
        "repo",
        lua.create_function(move |_, (path, parent): (String, Option<String>)| {
            let key = format!("repo:{path}");
            Ok(b.spawn(Some(key), move |_| {
                let loc = RepoLocation { path: path.into(), parent: parent.map(PathBuf::from) };
                Ok(load_repo(&loc))
            }))
        })?,
    )?;

    let b = bridge.clone();
    exports.set(
        "history",
        lua.create_function(move |_, (repo, all_branches, limit): (String, bool, usize)| {
            // Key None: the Lua side keys per repo (`graph:<path>`).
            Ok(b.spawn(None, move |_| {
                // git's own first stderr line, not the argv that failed: the
                // pane shows this text and the command is 150 cells of noise.
                history(&PathBuf::from(repo), &HistoryOpts { all_branches, limit })
                    .map_err(|e| e.summary())
            }))
        })?,
    )?;

    let b = bridge.clone();
    exports.set(
        "stage",
        lua.create_function(move |_, (repo, paths): (String, Vec<String>)| {
            Ok(b.spawn(None, move |_| {
                stage(&PathBuf::from(repo), &paths).map(|()| true).map_err(|e| e.to_string())
            }))
        })?,
    )?;

    let b = bridge.clone();
    exports.set(
        "unstage",
        lua.create_function(move |_, (repo, paths): (String, Vec<String>)| {
            Ok(b.spawn(None, move |_| {
                unstage(&PathBuf::from(repo), &paths).map(|()| true).map_err(|e| e.to_string())
            }))
        })?,
    )?;

    exports.set(
        "discard",
        lua.create_function(move |_, (repo, tracked, untracked): (String, Vec<String>, Vec<String>)| {
            Ok(bridge.spawn(None, move |_| {
                discard(&PathBuf::from(repo), &tracked, &untracked).map(|()| true).map_err(|e| e.to_string())
            }))
        })?,
    )?;
    Ok(exports)
}
