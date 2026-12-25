-- The interim diffview opens, extracted from init.lua: each open replaces the
-- previous diffview tab and runs in the editor window with the popup hidden.
-- The graph pane opens commit diffs through the same module until the commit
-- view lands.
local api = vim.api
local M = {}

-- The tab of the last interim diffview, so the next open replaces it instead of piling up tabs.
local diff_tab ---@type integer|nil
local popup ---@type kit.Popup|nil

--- Registers the popup whose editor window the diff opens in. Called once at ensure().
function M.attach(p) popup = p end

function M.close()
  if not (diff_tab and api.nvim_tabpage_is_valid(diff_tab)) then
    diff_tab = nil
    return
  end
  local current = api.nvim_get_current_tabpage()
  api.nvim_set_current_tabpage(diff_tab)
  pcall(vim.cmd.DiffviewClose)
  if api.nvim_tabpage_is_valid(current) then api.nvim_set_current_tabpage(current) end
  diff_tab = nil
end

-- Opens diffview with an argument list, which (unlike `:DiffviewOpen`) is never re-split on spaces; a test seam.
function M._open_diff(args) require('diffview').open(args) end

---@param args string[]
---@param opts? { hide_file_panel?: boolean }
function M.open(args, opts)
  popup:run_in_editor(function()
    M.close()
    M._open_diff(args)
    diff_tab = api.nvim_get_current_tabpage()
    -- A single-file diff doesn't need the file list; it would contain only a single file.
    if opts and opts.hide_file_panel then vim.cmd.DiffviewToggleFiles() end
  end)
end

return M
