local M = {}

local lib_ext = vim.uv.os_uname().sysname == 'Darwin' and 'dylib' or 'so'
local loaded = {}

local function rust_root()
  local src = debug.getinfo(1, 'S').source:sub(2)
  return vim.fs.normalize(vim.fs.dirname(src) .. '/../../rust')
end

--- Loads a built cargo cdylib `name`, or notifies once and returns nil.
--- A loaded module is cached, so every caller shares one module table.
--- With `quiet`, a missing module returns nil without a notification, for a
--- caller that has a fallback.
function M.load(name, quiet)
  if loaded[name] then return loaded[name] end
  local root = rust_root()
  local lib = ('%s/target/release/lib%s.%s'):format(root, name, lib_ext)
  local dir = vim.fn.stdpath('data') .. '/kit-native'
  local link = dir .. '/' .. name .. '.so'

  local ok, mod = false, nil
  if vim.uv.fs_stat(lib) then
    vim.fn.mkdir(dir, 'p')
    -- Re-pointed on every load so a rebuilt or moved checkout is never stale.
    vim.uv.fs_unlink(link)
    vim.uv.fs_symlink(lib, link)
    local entry = dir .. '/?.so'
    if not package.cpath:find(entry, 1, true) then
      package.cpath = entry .. ';' .. package.cpath
    end
    package.loaded[name] = nil
    ok, mod = pcall(require, name)
  end
  if not ok then
    if quiet then return nil end
    vim.notify(
      ('%s: native module not built. Run: cargo build --release --manifest-path %s/Cargo.toml'):format(name, root),
      vim.log.levels.WARN
    )
    return nil
  end
  loaded[name] = mod
  return mod
end

return M
