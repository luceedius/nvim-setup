-- Tiled floating panes that look like one bordered frame. Hiding keeps the
-- windows (and so cursor, scroll and folds); the buffers outlive the windows,
-- so a popup torn down by `:q` or a tabpage switch is rebuilt with its content.
local api = vim.api

---@class kit.PaneSpec
---@field id string
---@field width? integer inner width in cells; at most one pane omits it and fills the rest
---@field title? fun(focused: boolean): {[1]: string, [2]: string}[]
---@field hints? {[1]: string, [2]: string}[] key/word pairs shown in the footer while focused
---@field filetype? string
---@field on_create? fun(buf: integer, win: integer) called each time the pane's window is (re)built

local SINGLE = { '╭', '─', '╮', '│', '╯', '─', '╰', '│' }
local FIRST = { '╭', '─', '┬', '│', '┴', '─', '╰', '│' }
local MIDDLE = { '', '─', '┬', '│', '┴', '─', '', '' }
local LAST = { '', '─', '╮', '│', '╯', '─', '', '' }

local function is_float(win) return api.nvim_win_get_config(win).relative ~= '' end

local function set_winhl(win, active)
  vim.wo[win].winhighlight = 'Normal:KitPopupNormal,FloatBorder:KitPopupBorder,WinBar:KitPopupNormal,'
    .. 'WinBarNC:KitPopupNormal,CursorLine:' .. (active and 'KitPopupCursorLine' or 'KitPopupCursorLineNC')
end

-- Window options of a pane. Reapplied after a foreign buffer passed through the
-- window, since that swaps in the window options saved for the other buffer.
local function setup_win(win)
  local wo = vim.wo[win]
  wo.cursorline, wo.number, wo.relativenumber, wo.signcolumn, wo.wrap = true, false, false, 'no', false
  -- The blank row under the top border; a winbar never scrolls away.
  wo.winbar = ' '
  set_winhl(win, false)
end

-- Footer chunks for `hints`, dropping trailing hints until at least one border
-- cell is left before them in `width` cells.
local function footer(hints, width)
  local n, used = #hints, 0
  for i, h in ipairs(hints) do
    used = used + vim.fn.strdisplaywidth(h[1] .. ' ' .. h[2]) + (i > 1 and 2 or 0)
    if used + 2 >= width then
      n = i - 1
      break
    end
  end
  if n == 0 then return '' end
  local chunks = { { ' ', 'KitHintText' } }
  for i = 1, n do
    if i > 1 then chunks[#chunks + 1] = { '  ', 'KitHintText' } end
    chunks[#chunks + 1] = { hints[i][1], 'KitHintKey' }
    chunks[#chunks + 1] = { ' ' .. hints[i][2], 'KitHintText' }
  end
  chunks[#chunks + 1] = { ' ', 'KitHintText' }
  return chunks
end

---@class kit.Popup
---@field panes kit.PaneSpec[]
---@field margin { row: integer, col: integer }
---@field bufs table<string, integer>
---@field wins table<string, integer> empty while the popup is destroyed
---@field cursors table<string, integer[]> pane cursors, restored when windows are rebuilt
---@field focused string id of the last focused pane
---@field hidden boolean
---@field editor? integer the editor window that was current before show()
---@field redirecting boolean true while moving a foreign buffer out of a pane
local Popup = {}
Popup.__index = Popup

local M = {}

---@param opts { panes: kit.PaneSpec[], margin?: { row: integer, col: integer } }
---@return kit.Popup
function M.new(opts)
  local self = setmetatable({
    panes = opts.panes,
    margin = opts.margin or { row = 2, col = 4 },
    bufs = {},
    wins = {},
    cursors = {},
    focused = opts.panes[1].id,
    hidden = true,
    redirecting = false,
  }, Popup)
  for _, pane in ipairs(self.panes) do
    local buf = api.nvim_create_buf(false, true)
    -- A name stops `:edit` from reusing an empty pane buffer for the file.
    -- Buffer numbers are never reused, so names stay unique across module reloads.
    api.nvim_buf_set_name(buf, ('kit-popup://%d/%s'):format(buf, pane.id))
    local bo = vim.bo[buf]
    bo.buftype, bo.bufhidden, bo.buflisted, bo.swapfile = 'nofile', 'hide', false, false
    if pane.filetype then bo.filetype = pane.filetype end
    self.bufs[pane.id] = buf
    self:_map_keys(buf)
  end
  self.group = api.nvim_create_augroup('kit.popup.' .. self.bufs[self.panes[1].id], { clear = true })
  self:_create_autocmds()
  return self
end

function Popup:_map_keys(buf)
  local function map(lhs, fn) vim.keymap.set('n', lhs, fn, { buffer = buf, nowait = true, silent = true }) end
  map('<Tab>', function() self:focus_next(1) end)
  map('<S-Tab>', function() self:focus_next(-1) end)
  map('<C-l>', function() self:focus_next(1) end)
  map('<C-h>', function() self:focus_next(-1) end)
  map('q', function() self:hide() end)
  map('<Esc>', function() self:hide() end)
end

function Popup:_create_autocmds()
  local g = self.group
  api.nvim_create_autocmd('WinEnter', { group = g, callback = function()
    local win = api.nvim_get_current_win()
    local id = self:_pane_of(win)
    if id then
      self:_entered(id)
    elseif not is_float(win) then
      -- A split or help window opened from a pane would sit under the popup.
      if self:visible() then self:hide() end
      -- `:vsplit` from a pane shows the pane buffer, maps and all, in a normal window.
      if self:_owns(api.nvim_win_get_buf(win)) then vim.schedule(function() self:_evict(win) end) end
    end
  end })
  api.nvim_create_autocmd('WinLeave', { group = g, callback = function()
    local win = api.nvim_get_current_win()
    if self:_pane_of(win) then set_winhl(win, false) end
  end })
  api.nvim_create_autocmd('WinClosed', { group = g, callback = function(args)
    -- Forgetting the windows first makes the siblings' own WinClosed a no-op.
    if self:_pane_of(tonumber(args.match)) then self:_close(self:_forget_windows()) end
  end })
  api.nvim_create_autocmd('VimResized', { group = g, callback = function()
    if not self:visible() then return end
    self:_apply_layout()
    -- The layout may have narrowed the last pane, so the footer hints must refit.
    self:refresh_chrome()
  end })
  api.nvim_create_autocmd('BufWinEnter', { group = g, callback = function(args)
    if self.redirecting then return end
    local win = api.nvim_get_current_win()
    local id = self:_pane_of(win)
    if id and args.buf ~= self.bufs[id] then
      -- Let the command that loaded the buffer (`:e +N`, `gd`) finish positioning first.
      vim.schedule(function() self:_redirect(win, id, args.buf) end)
    end
  end })
end

function Popup:_owns(buf)
  for _, b in pairs(self.bufs) do
    if b == buf then return true end
  end
  return false
end

-- Takes a pane buffer out of normal window `win`: closes the window, or, when
-- it is the last one on its tabpage, gives it an empty buffer.
function Popup:_evict(win)
  if not (api.nvim_win_is_valid(win) and self:_owns(api.nvim_win_get_buf(win))) then return end
  local normal = vim.tbl_filter(function(w) return not is_float(w) end,
    api.nvim_tabpage_list_wins(api.nvim_win_get_tabpage(win)))
  if #normal > 1 then
    api.nvim_win_close(win, true)
  else
    local scratch = api.nvim_create_buf(false, true)
    vim.bo[scratch].bufhidden = 'wipe'
    api.nvim_win_set_buf(win, scratch)
  end
end

function Popup:_pane_of(win)
  for id, w in pairs(self.wins) do
    if w == win then return id end
  end
end

-- True when every pane window exists on the current tabpage.
function Popup:_alive()
  if next(self.wins) == nil then return false end
  local tab = api.nvim_get_current_tabpage()
  for _, win in pairs(self.wins) do
    if not api.nvim_win_is_valid(win) or api.nvim_win_get_tabpage(win) ~= tab then return false end
  end
  return true
end

-- Window configs for the current screen size. Positions are of the outer
-- top-left corner (border included); widths and heights are inner sizes.
function Popup:_layout()
  local m, n = self.margin, #self.panes
  local fixed, has_fill = 0, false
  for _, p in ipairs(self.panes) do
    if p.width then fixed = fixed + p.width else has_fill = true end
  end
  -- Outer frame width: the panes plus n + 1 border columns.
  local outer = has_fill and (vim.o.columns - 2 * m.col) or (fixed + n + 1)
  local col = has_fill and m.col or math.floor((vim.o.columns - outer) / 2)
  local height = math.max(1, vim.o.lines - 2 * m.row - 1 - 2)
  local configs = {}
  for i, p in ipairs(self.panes) do
    local width = p.width or math.max(1, outer - fixed - n - 1)
    configs[p.id] = {
      relative = 'editor', row = m.row, col = col, width = width, height = height,
      border = n == 1 and SINGLE or i == 1 and FIRST or i == n and LAST or MIDDLE,
    }
    col = col + width + (i == 1 and 2 or 1)
  end
  return configs
end

function Popup:_apply_layout()
  for id, c in pairs(self:_layout()) do
    c.hide = false
    api.nvim_win_set_config(self.wins[id], c)
  end
end

function Popup:_build()
  local configs = self:_layout()
  for _, p in ipairs(self.panes) do
    local buf, c = self.bufs[p.id], configs[p.id]
    c.style, c.hide = 'minimal', true
    local win = api.nvim_open_win(buf, false, c)
    self.wins[p.id] = win
    setup_win(win)
    local cur = self.cursors[p.id]
    if cur then
      api.nvim_win_set_cursor(win, { math.min(cur[1], api.nvim_buf_line_count(buf)), cur[2] })
    end
    if p.on_create then p.on_create(buf, win) end
  end
end

-- Drops the window handles (keeping their cursors) and returns them.
function Popup:_forget_windows()
  local wins = self.wins
  self.wins, self.hidden = {}, true
  for id, win in pairs(wins) do
    if api.nvim_win_is_valid(win) then self.cursors[id] = api.nvim_win_get_cursor(win) end
  end
  return wins
end

function Popup:_close(wins)
  for _, win in pairs(wins) do
    if api.nvim_win_is_valid(win) then api.nvim_win_close(win, true) end
  end
end

-- The remembered editor window, or any normal window on this tabpage if it is gone.
function Popup:_editor_win()
  local w = self.editor
  if not (w and api.nvim_win_is_valid(w) and api.nvim_win_get_tabpage(w) == api.nvim_get_current_tabpage()) then
    for _, cand in ipairs(api.nvim_tabpage_list_wins(0)) do
      if not is_float(cand) then w = cand break end
    end
    self.editor = w
  end
  return w
end

function Popup:_entered(id)
  self.focused = id
  set_winhl(self.wins[id], true)
  self:refresh_chrome()
end

function Popup:_redirect(win, id, buf)
  if not api.nvim_win_is_valid(win) or api.nvim_win_get_buf(win) ~= buf then return end
  local cursor = api.nvim_win_get_cursor(win)
  self.redirecting = true
  api.nvim_win_set_buf(win, self.bufs[id])
  setup_win(win)
  self:hide()
  local editor = self:_editor_win()
  api.nvim_win_set_buf(editor, buf)
  api.nvim_win_set_cursor(editor, cursor)
  api.nvim_set_current_win(editor)
  self.redirecting = false
end

function Popup:show()
  local cur = api.nvim_get_current_win()
  if not self:_pane_of(cur) and not is_float(cur) then self.editor = cur end
  if not self:_alive() then
    self:_close(self:_forget_windows())
    self:_build()
  end
  self.hidden = false
  self:_apply_layout()
  self:focus(self.focused)
end

function Popup:hide()
  -- Set first: leaving the pane enters the editor window, and WinEnter must not hide again.
  self.hidden = true
  if self:_pane_of(api.nvim_get_current_win()) then api.nvim_set_current_win(self:_editor_win()) end
  for _, win in pairs(self.wins) do
    if api.nvim_win_is_valid(win) then api.nvim_win_set_config(win, { hide = true }) end
  end
end

function Popup:toggle()
  if self:visible() then self:hide() else self:show() end
end

---@return boolean
function Popup:visible() return not self.hidden and self:_alive() end

---@return integer
function Popup:buf(id) return self.bufs[id] end

---@return integer|nil nil unless the popup's windows exist on the current tabpage
function Popup:win(id) return self:_alive() and self.wins[id] or nil end

function Popup:focus(id)
  local win = self.wins[id]
  if not (win and api.nvim_win_is_valid(win)) then return end
  api.nvim_set_current_win(win)
  -- WinEnter does not fire inside a non-nested autocmd, or when win was already current.
  self:_entered(id)
end

---@param delta 1|-1
function Popup:focus_next(delta)
  local n = #self.panes
  for i, p in ipairs(self.panes) do
    if p.id == self.focused then
      return self:focus(self.panes[(i - 1 + delta) % n + 1].id)
    end
  end
end

-- Re-renders every pane's title and the focused pane's hints in the footer.
function Popup:refresh_chrome()
  local hints = {}
  for _, p in ipairs(self.panes) do
    if p.id == self.focused then hints = p.hints or {} end
  end
  for i, p in ipairs(self.panes) do
    local win, c = self.wins[p.id], {}
    if win and api.nvim_win_is_valid(win) then
      if p.title then
        c.title = { { '─', 'KitPopupBorder' }, unpack(p.title(p.id == self.focused)) }
        c.title_pos = 'left'
      end
      if i == #self.panes then
        c.footer = footer(hints, api.nvim_win_get_width(win))
        c.footer_pos = 'right'
      end
      if next(c) then api.nvim_win_set_config(win, c) end
    end
  end
end

---@param path string
---@param lnum? integer
function Popup:open_in_editor(path, lnum)
  self:run_in_editor(function()
    vim.cmd(('edit %s%s'):format(lnum and ('+' .. lnum .. ' ') or '', vim.fn.fnameescape(path)))
  end)
end

-- Hides the popup, makes the editor window current, then calls `fn`.
---@param fn fun()
function Popup:run_in_editor(fn)
  self:hide()
  api.nvim_set_current_win(self:_editor_win())
  fn()
end

return M
