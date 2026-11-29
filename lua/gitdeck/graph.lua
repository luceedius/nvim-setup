-- The graph pane: one row per commit from the native history, drawn top-down
-- with lane gutters, label pills and a right-aligned block. Rendering mirrors
-- the workspace pane: spans for a decoration provider, one render per applied
-- result; the provider paints only the rows a redraw actually covers.
local api = vim.api
local decor = require('kit.decor')
local diff = require('gitdeck.diff')
local help = require('gitdeck.help')
local pill = require('kit.pill')

local M = {}

local PANE = 'graph'
-- Commits per page request. The native call takes an explicit limit, so Lua
-- owns the number.
local PAGE = 300
-- How close to the last drawn row a cursor move starts the next page.
local PAGE_NEAR = 15
local HELP = {
  { '⏎', 'open the commit diff (interim)' },
  { 'c', 'compare with the worktree; two rows compare each other' },
  { 'y', 'yank the full hash' },
  { 'a', 'all branches / current branch' },
  { '/', 'search messages' },
  { 'g?', 'show these keys' },
  { 'q', 'hide' },
  { '<Esc>', 'hide' },
  { '<Tab>', 'next pane' },
}
local HELP_TITLE = { { ' keys ', 'KitPopupTitle' } }
-- u8::MAX, the lane cell's "no line" id (a lane past the cap or a spacer).
local NO_LINE = 255
local LANE_HL = { 'GitDeckGraph1', 'GitDeckGraph2', 'GitDeckGraph3', 'GitDeckGraph4', 'GitDeckGraph5' }

local state = {
  popup = nil, ---@type kit.Popup|nil
  client = nil, ---@type kit.BridgeClient|nil
  store = nil, ---@type gitdeck.Store|nil
  path = nil, ---@type string|nil path of the selected repo; its table is re-resolved from the store
  mode = 'all', ---@type 'all'|'branch'
  page = nil, ---@type table|nil the applied GraphPage { rows, lanes, has_more }
  pages = 0, ---@type integer full pages the drawn data spans
  loading = false, ---@type boolean a history request is in flight
  error = nil, ---@type string|nil the newest history failure
  width = nil, ---@type integer|nil width of the last render
  follow = false, ---@type boolean the pending page request should pin the cursor to the last row
  rows = {}, ---@type table<integer, table> buffer line -> { kind, row? } payload for the keys
  spans = {}, ---@type table<integer, {[1]: integer, [2]: integer, [3]: string}[]> 0-based row -> spans for decor
}
-- Request bookkeeping, store-style: under a key, an older result never draws
-- once a newer one has been applied. A key cannot see the pane switching repo
-- or mode, so results for a stale identity are dropped separately.
local seq, applied = 0, {}
local draw ---@type fun() results land here; defined once the row builders exist

local function info(msg) vim.notify(msg, vim.log.levels.INFO) end

-- Compact relative age of `t`, capped at 99y; drawn right-aligned in 3 cells.
function M.age(now, t)
  local s = now - t
  if s < 60 then return 'now' end
  if s < 3600 then return math.floor(s / 60) .. 'm' end
  if s < 86400 then return math.floor(s / 3600) .. 'h' end
  if s < 7 * 86400 then return math.floor(s / 86400) .. 'd' end
  if s < 30 * 86400 then return math.floor(s / (7 * 86400)) .. 'w' end
  if s < 365 * 86400 then return math.floor(s / (30 * 86400)) .. 'mo' end
  return math.min(99, math.floor(s / (365 * 86400))) .. 'y'
end

-- The store's current table for the selected path, or nil once the repo
-- vanished; the store replaces repo tables on every refresh, so the selection
-- is re-resolved each time it is drawn or acted on.
local function current_repo()
  if not (state.store and state.path) then return nil end
  for _, r in ipairs(state.store:repos()) do
    if r.path == state.path then return r end
  end
end

-- Asks the native module for `limit` commits of the selected repo. The result
-- draws only when no newer request under its key was applied first and the
-- pane has not since moved to another repo or mode.
local function request(limit)
  local repo = current_repo()
  if not repo then return end
  seq = seq + 1
  local s, path, mode = seq, state.path, state.mode
  local key = 'graph:' .. path
  state.loading = true
  state.client:call('history', path, mode == 'all', limit, function(ok, value)
    if s < (applied[key] or 0) then return end
    if state.path ~= path or state.mode ~= mode then return end
    applied[key] = s
    local follow = state.follow
    state.follow = false
    if not ok then
      state.error, state.loading = value, false
      return draw()
    end
    state.page, state.error, state.loading = value, nil, false
    if value.has_more then state.pages = state.pages + 1 end
    draw()
    -- A landing from maybe_page grew the page under a cursor parked at its end:
    -- keep the cursor on the new last row, not where the old one was.
    local win = state.popup and state.popup:win(PANE)
    if follow and win and state.popup:visible() then
      api.nvim_win_set_cursor(win, { api.nvim_buf_line_count(state.popup:buf(PANE)), 0 })
    end
  end)
end

-- Display widths, memoized for the short strings the gutter repeats every row
-- (glyphs, the hash, the age); longer text keeps going through the bridge.
local widths = {}
local function display_width(s)
  local w = widths[s]
  if w == nil then
    w = vim.fn.strdisplaywidth(s)
    if #s <= 8 then widths[s] = w end
  end
  return w
end

-- Cuts `s` to at most `cells` display cells on a character boundary, ending in
-- an ellipsis when something was removed. Pure-ASCII text — the common subject —
-- has display width == byte length, so the cut needs no per-step width bridge.
-- Control chars take the slow path: a tab renders to the tabstop and `[%c]`
-- shows as a 2-cell ^X, neither equal to its byte count.
local function truncate(s, cells)
  if s:find('[\128-\255]') or s:find('%c') then
    if vim.fn.strdisplaywidth(s) <= cells then return s end
    if cells < 1 then return '' end
    local n = vim.fn.strchars(s)
    while n > 0 and vim.fn.strdisplaywidth(vim.fn.strcharpart(s, 0, n)) + 1 > cells do n = n - 1 end
    return vim.fn.strcharpart(s, 0, n) .. '…'
  end
  if #s <= cells then return s end
  if cells < 1 then return '' end
  return s:sub(1, cells - 1) .. '…'
end

local function pad_left(s, cells) return string.rep(' ', math.max(0, cells - display_width(s))) .. s end

-- Cell colour: the main line is yellow, a lane keeps its cycle colour for its
-- whole length, anything past the cap draws dim.
local function cell_hl(line)
  if line == NO_LINE then return 'GitDeckGraphDim' end
  if line == 0 then return 'GitDeckGraphMain' end
  return LANE_HL[(line - 1) % 5 + 1]
end

-- One commit row: the lane gutter, the message, the pills after it, and the
-- author/hash/age block right-aligned. The message is cut so pills and block
-- always fit; a pinned pill that alone exceeds the budget may still push the
-- line past `width`. Returns the line and its highlight spans (0-based bytes).
local function commit_row(row, width)
  local parts, spans = {}, {}
  -- `col` is the byte offset (span columns), `cells` the display width (layout).
  local col, cells = 0, 0
  local function part(text, hl)
    parts[#parts + 1] = text
    if hl then spans[#spans + 1] = { col, col + #text, hl } end
    col = col + #text
    cells = cells + display_width(text)
  end

  for _, cell in ipairs(row.cells) do
    part(cell.glyph, cell.glyph ~= ' ' and cell_hl(cell.line) or nil)
  end
  part(' ')

  -- The right block first: its width bounds everything drawn before it.
  local right, right_w = {}, 0
  if row.author then right[#right + 1] = { row.author, 'GitDeckAuthorDim' } end
  right[#right + 1] = { row.short, 'GitDeckHashFaint' }
  right[#right + 1] = { pad_left(M.age(os.time(), row.time), 3), 'GitDeckAgeDim' }
  local right_parts = {}
  for i, r in ipairs(right) do
    if i > 1 then
      right_parts[#right_parts + 1] = '  '
      right_w = right_w + 2
    end
    right_parts[#right_parts + 1] = r
    right_w = right_w + display_width(r[1])
  end

  local budget = width - cells - right_w - 2
  local pills = pill.chunks(row.labels, budget)
  part(truncate(row.message, budget - display_width(pills.text)), row.merge and 'GitDeckMergeMsg' or 'GitDeckGraphMsg')
  for _, s in ipairs(pills.spans) do
    spans[#spans + 1] = { s[1] + col, s[2] + col, s[3] }
  end
  part(pills.text)

  local pad = width - cells - right_w
  if pad > 0 then part(string.rep(' ', pad)) end
  for _, r in ipairs(right_parts) do
    if type(r) == 'string' then part(r) else part(r[1], r[2]) end
  end
  return table.concat(parts), spans
end

-- The pseudo-row above HEAD: a dotted join into HEAD's lane, an orange node
-- and the store's change counts. No hash or age: it is not a commit. The
-- gutter follows the page's widest row — an overflowed page draws one ⋯ cell
-- more than 2*lanes, wherever that row sits — and the counts are cut before
-- anything else, so the row stays within `width`.
local function uncommitted_row(repo, width, gutter)
  local counts = ('%d staged · %d unstaged'):format(#repo.staged, #repo.unstaged)
  local pre = '┊' .. string.rep(' ', gutter - 1) .. ' '
  local text = ' Uncommitted changes  '
  counts = truncate(counts, width - 1 - vim.fn.strdisplaywidth(pre) - vim.fn.strdisplaywidth(text))
  local line = pre .. '◎' .. text .. counts
  local spans = {
    { 0, 3, 'GitDeckGraphDim' },
    { #pre, #pre + 3, 'GitDeckUncommitted' },
    { #line - #counts, #line, 'GitdeckDim' },
  }
  return line .. string.rep(' ', math.max(0, width - vim.fn.strdisplaywidth(line))), spans
end

function draw()
  if not (state.popup and state.store) then return end
  local win = state.popup:win(PANE)
  if not (win and state.popup:visible()) then return end
  local buf = state.popup:buf(PANE)
  local width = api.nvim_win_get_width(win)

  local repo = current_repo()
  local lines, spans, index = {}, {}, {}
  local function notice(text, hl)
    text = truncate(text, width)
    lines[1] = text
    spans[0] = { { 0, #text, hl } }
    index[1] = { kind = 'notice', label = text }
  end

  if not repo then
    notice('select a repo (l or ⏎)', 'GitdeckDim')
  elseif state.error then
    if repo.unborn then
      notice('no commits yet', 'GitdeckDim')
    else
      notice(vim.split(state.error, '\n')[1], 'GitdeckError')
    end
  elseif not state.page then
    notice('Loading…', 'GitdeckDim')
  elseif #state.page.rows == 0 then
    notice('no commits yet', 'GitdeckDim')
  else
    -- Spec §3: the pseudo-row sits directly above HEAD's row — the one carrying
    -- the checked-out or detached pill; when the page cut HEAD's row off, it
    -- stays on the first line. The gutter is the page's widest row, so an ⋯
    -- deeper in the page aligns it too.
    local dirty = #repo.staged + #repo.unstaged > 0
    local head_at, gutter = nil, 0
    for n, row in ipairs(state.page.rows) do
      if dirty and not head_at then
        for _, l in ipairs(row.labels) do
          if l.kind == 'checked_out' or l.kind == 'detached' then head_at = n break end
        end
      end
      if #row.cells > gutter then gutter = #row.cells end
    end

    local i = 1
    for n, row in ipairs(state.page.rows) do
      if dirty and n == (head_at or 1) then
        lines[i], spans[i - 1] = uncommitted_row(repo, width, gutter)
        index[i] = { kind = 'uncommitted' }
        i = i + 1
      end
      lines[i], spans[i - 1] = commit_row(row, width)
      index[i] = { kind = 'commit', row = row }
      i = i + 1
    end
  end

  state.width = width
  state.rows, state.spans = index, spans
  vim.bo[buf].modifiable = true
  api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  vim.bo[buf].modifiable = false
  -- A refresh or page re-renders under the cursor: keep it on its row.
  api.nvim_win_set_cursor(win, { math.min(api.nvim_win_get_cursor(win)[1], math.max(1, #lines)), 0 })
end

-- The payload of the row under the cursor, or nil on a notice row.
local function current()
  if not (state.popup and state.popup:win(PANE)) then return nil end
  return state.rows[api.nvim_win_get_cursor(0)[1]]
end

-- Diffview resolves the repo from its cwd, and the popup's root usually is not
-- the selected repo; pin the repo the way the workspace pane's file opens do.
local function diff_args(...)
  local repo = current_repo()
  if not repo then return end
  local dir = vim.uv.fs_realpath(repo.path) or repo.path
  return { '-C' .. vim.fn.fnameescape(dir), ... }
end

local function on_enter()
  local cur = current()
  if not cur then return end
  if cur.kind == 'uncommitted' then return info('review changes from the workspace pane') end
  if cur.row then diff.open(diff_args(cur.row.hash)) end
end

-- `c` on one row: the commit against the worktree; on the pseudo row the
-- worktree itself (no revs is diffview's worktree vs HEAD). A notice
-- row explains itself instead of doing nothing.
local function on_compare()
  local cur = current()
  if not cur then return end
  if cur.kind == 'uncommitted' then return diff.open(diff_args()) end
  if cur.row then return diff.open(diff_args(cur.row.hash)) end
  if cur.kind == 'notice' then return info('Nothing to compare: ' .. cur.label) end
end

-- `c` over selected rows: the two commits compare older → newer (spec §6).
-- Rows without commits do nothing. The selection bounds come from `v` and `.`
-- — the `<`/`>` marks are not updated until visual mode ends.
local function on_compare_visual()
  local a, b = vim.fn.line('v'), vim.fn.line('.')
  local first, last = state.rows[math.min(a, b)], state.rows[math.max(a, b)]
  if not (first and first.row and last and last.row) then return end
  if a == b then return diff.open(diff_args(first.row.hash)) end
  -- The graph draws newest first, so the lower row is the older rev.
  diff.open(diff_args(last.row.hash .. '..' .. first.row.hash))
end

local function on_yank()
  local cur = current()
  if not cur then return end
  if not cur.row then
    if cur.kind == 'notice' then return info('Nothing to yank: ' .. cur.label) end
    return
  end
  vim.fn.setreg('"', cur.row.hash)
  vim.fn.setreg('+', cur.row.hash)
  info('Yanked ' .. cur.row.short)
end

-- `a`: everything on all branches, or the current branch only. Either way the
-- current limit is re-requested, so drawn depth survives the flip.
local function flip_mode()
  state.mode = state.mode == 'all' and 'branch' or 'all'
  request(PAGE * (state.pages + 1))
end

-- Starts the next page once the cursor closes on the end of what is drawn.
local function maybe_page()
  local page = state.page
  if not (page and page.has_more) or state.loading then return end
  if api.nvim_buf_line_count(0) - api.nvim_win_get_cursor(0)[1] >= PAGE_NEAR then return end
  state.follow = true
  request(PAGE * (state.pages + 1))
end

local function map_keys(buf)
  local function map(lhs, fn, mode)
    vim.keymap.set(mode or 'n', lhs, fn, { buffer = buf, nowait = true, silent = true })
  end
  map('<CR>', on_enter)
  map('c', on_compare)
  map('c', on_compare_visual, 'x')
  map('y', on_yank)
  map('a', flip_mode)
  map('g?', function() help.show(HELP_TITLE, HELP) end)
  -- `/` stays native search: no mapping.
  api.nvim_create_autocmd('CursorMoved', { group = api.nvim_create_augroup('gitdeck.graph', { clear = true }),
    buffer = buf, callback = maybe_page })
end

--- Wires the pane to the popup, the bridge and the store. Called once from
--- init.ensure(); a rebuilt store arrives through set_store.
---@param opts { popup: kit.Popup, client: kit.BridgeClient, store: gitdeck.Store|nil }
function M.attach(opts)
  state.popup, state.client, state.store = opts.popup, opts.client, opts.store
  local buf = opts.popup:buf(PANE)
  vim.bo[buf].modifiable = false
  map_keys(buf)
  -- The graph ns belongs to this buffer alone; decor refuses a second one.
  decor.attach(buf, api.nvim_create_namespace('gitdeck-graph'), function() return state.spans end)
end

--- Points the pane at the store init built last (a root change replaces it).
---@param store gitdeck.Store
function M.set_store(store) state.store = store end

--- Selects `repo` (the store's table) or clears the selection with nil.
---@param repo table|nil
function M.set_repo(repo)
  local path = repo and repo.path or nil
  local changed = path ~= state.path
  state.path = path
  state.page, state.error, state.loading = nil, nil, false
  state.pages = 0
  state.follow = false
  if state.path then
    -- The new history starts at the top; draw() keeps the cursor there.
    local win = state.popup and state.popup:win(PANE)
    if changed and win then api.nvim_win_set_cursor(win, { 1, 0 }) end
    request(PAGE)
  else
    draw()
  end
  -- The title carries the selected repo; refresh it even without a focus change.
  if state.popup and state.popup:visible() then state.popup:refresh_chrome() end
end

--- A store change for `path`: the selected repo's data moved (new counts, a
--- new HEAD), so the current limit is re-requested.
---@param path string|nil
function M.on_store_change(path)
  if state.path and path == state.path then request(PAGE * (state.pages + 1)) end
end

---@return 'all' | 'branch'
function M.mode() return state.mode end

--- The selected repo's current store table, or nil.
function M.repo() return current_repo() end

--- Re-renders for the popup chrome (VimResized): only a width change redraws.
function M.render()
  if not (state.popup and state.store) then return end
  local win = state.popup:win(PANE)
  if not (win and state.popup:visible()) then return end
  if api.nvim_win_get_width(win) ~= state.width then draw() end
end

return M
