-- The keys float both panes open (`?`, or `g?` in the graph): a centered list
-- of {key, description} pairs, closed by any key.
local api = vim.api
local M = {}

--- Shows `list` ({key, description} pairs) under `title` chunks.
---@param title {[1]: string, [2]: string}[]
---@param list {[1]: string, [2]: string}[]
function M.show(title, list)
  local key_w = 0
  for _, h in ipairs(list) do key_w = math.max(key_w, vim.fn.strdisplaywidth(h[1])) end
  local lines = vim.tbl_map(function(h)
    return (' %s%s  %s '):format(h[1], string.rep(' ', key_w - vim.fn.strdisplaywidth(h[1])), h[2])
  end, list)
  local width = 0
  for _, l in ipairs(lines) do width = math.max(width, vim.fn.strdisplaywidth(l)) end
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  local win = api.nvim_open_win(buf, false, {
    relative = 'editor', style = 'minimal', border = 'rounded', zindex = 60,
    width = width, height = #lines,
    row = math.floor((vim.o.lines - #lines) / 2) - 1, col = math.floor((vim.o.columns - width) / 2),
    title = title, title_pos = 'left',
  })
  vim.wo[win].winhighlight = 'Normal:KitPopupNormal,FloatBorder:KitPopupBorder'
  vim.cmd.redraw()
  pcall(vim.fn.getcharstr) -- any key closes it; <C-c> raises
  api.nvim_win_close(win, true)
  api.nvim_buf_delete(buf, { force = true })
end

return M
