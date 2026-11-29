use std::sync::Arc;

use mlua::serde::SerializeOptions;
use mlua::{Lua, LuaSerdeExt, Table};

use crate::Bridge;

/// Adds `wake_fd()` and `poll()` to `exports`. `poll` returns
/// `{ {id, ok=true, value} | {id, ok=false, err} | {id, cancelled=true} }`.
pub fn export(lua: &Lua, bridge: Arc<Bridge>, exports: &Table) -> mlua::Result<()> {
    let b = bridge.clone();
    exports.set("wake_fd", lua.create_function(move |_, ()| Ok(b.wake_fd()))?)?;

    exports.set(
        "poll",
        lua.create_function(move |lua, ()| {
            let out = lua.create_table()?;
            for c in bridge.drain() {
                let item = lua.create_table()?;
                item.set("id", c.id)?;
                match c.result {
                    Ok(v) => {
                        item.set("ok", true)?;
                        // `None` must be Lua nil: mlua's default null sentinel is truthy userdata.
                        let opts = SerializeOptions::new().serialize_none_to_null(false);
                        item.set("value", lua.to_value_with(&v, opts)?)?;
                    }
                    Err(e) => {
                        item.set("ok", false)?;
                        item.set("err", e)?;
                    }
                }
                out.raw_push(item)?;
            }
            for id in bridge.drain_cancelled() {
                let item = lua.create_table()?;
                item.set("id", id)?;
                item.set("cancelled", true)?;
                out.raw_push(item)?;
            }
            Ok(out)
        })?,
    )?;
    Ok(())
}
