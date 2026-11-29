use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use md_core::render;
use mlua::{Lua, Table};
use nvim_bridge::Bridge;

static BRIDGE: OnceLock<Arc<Bridge>> = OnceLock::new();

fn bridge() -> mlua::Result<Arc<Bridge>> {
    if let Some(b) = BRIDGE.get() {
        return Ok(b.clone());
    }
    // One rendering at a time is enough: a newer request under the same key
    // replaces the older one.
    let b = Bridge::new(1).map_err(mlua::Error::external)?;
    Ok(BRIDGE.get_or_init(|| b).clone())
}

#[mlua::lua_module]
fn mdview_native(lua: &Lua) -> mlua::Result<Table> {
    let exports = lua.create_table()?;
    let bridge = bridge()?;
    nvim_bridge::export(lua, bridge.clone(), &exports)?;

    // render(key, markdown, width, base_dir) -> job id. The result is
    // `{ lines, looks, spans }`, see md_core::Rendered.
    exports.set(
        "render",
        lua.create_function(
            move |_, (key, markdown, width, base_dir): (String, String, u16, Option<String>)| {
                Ok(bridge.spawn(Some(key), move |_| {
                    let base_dir = base_dir.map(PathBuf::from);
                    render(&markdown, width, base_dir.as_deref())
                }))
            },
        )?,
    )?;
    Ok(exports)
}
