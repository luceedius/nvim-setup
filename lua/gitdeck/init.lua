-- The gitdeck popup: one workspace pane over a store of the workspace root's
-- repos. The popup lives for the whole session; the store is rebuilt when the
-- root changes.
local api = vim.api
local decor = require('kit.decor')
local tree = require('kit.tree')
local diff = require('gitdeck.diff')
local graph = require('gitdeck.graph')
local help = require('gitdeck.help')
local workspace = require('gitdeck.workspace')
local watch = require('gitdeck.watch')

local M = {}

local PANE = 'workspace'
local NS = api.nvim_create_namespace('gitdeck')
local HELP = {
  { '⏎', 'open file / toggle repo or folder' },
  { 'l', 'expand (and select a repo)' },
  { 'h', 'collapse / go to parent' },
  { 's', 'stage' },
  { 'u', 'unstage' },
  { 'x', 'discard unstaged changes' },
  { '?', 'show these keys' },
  { 'q', 'hide' },
  { '<Esc>', 'hide' },
  { '<Tab>', 'next pane' },
}
local STAGED_NO_DISCARD = "Staged changes can't be discarded — unstage them first (u)"

local state = {
  root = nil, ---@type string|nil fixed by setup(); nil follows the cwd
  client = nil, ---@type kit.BridgeClient|nil
  popup = nil, ---@type kit.Popup|nil
  store = nil, ---@type gitdeck.Store|nil
  ui = { expanded = {}, selected = nil },
  rows = {}, ---@type kit.TreeItem[] rows[i] is buffer line i
  spans = {}, ---@type table<integer, {[1]: integer, [2]: integer, [3]: string}[]> row -> highlight spans for decor
  index = {}, ---@type table<string, integer> item id -> its line
  parent = {}, ---@type table<string, kit.TreeItem> item id -> its parent item
  width = nil, ---@type integer|nil width of the last render
}

-- Runs an Ex command in the editor window; a test seam.
function M._exec(cmd) vim.cmd(cmd) end

local function info(msg) vim.notify(msg, vim.log.levels.INFO) end

-- Line to put the cursor on after a re-render. It follows `old[i]`; when that
-- row vanished it stays inside the same repo (so the next `s` or `x` can't hit
-- another one): the nearest surviving row after it, else before it, else the repo row.
local function cursor_line(old, i)
  local function line(item) return item and state.index[item.id] end
  if line(old[i]) then return line(old[i]) end
  local repo = old[i] and old[i].data.repo
  if repo then
    local function same(item) return item.data.repo and item.data.repo.path == repo.path and line(item) end
    for j = i + 1, #old do if same(old[j]) then return line(old[j]) end end
    for j = i - 1, 1, -1 do if same(old[j]) then return line(old[j]) end end
    if state.index['repo:' .. repo.path] then return state.index['repo:' .. repo.path] end
  end
  for j = i + 1, #old do if line(old[j]) then return line(old[j]) end end
  for j = i - 1, 1, -1 do if line(old[j]) then return line(old[j]) end end
  return 1
end

local function notice(text) return { id = 'notice', label = text, label_hl = 'GitdeckDim', data = { kind = 'notice' } } end

local function pane_items()
  local store = state.store
  if not store.loaded then
    if store.scan_error then
      return { notice('Scan failed: ' .. workspace.display(vim.split(store.scan_error, '\n')[1])) }
    end
    return { notice('Loading…') }
  end
  if #store:repos() == 0 then
    return { notice('No git repositories under ' .. vim.fn.fnamemodify(store.root, ':~')) }
  end
  return workspace.items(store:repos(), state.ui)
end

local function render()
  local popup = state.popup
  local win = popup:win(PANE)
  if not (win and popup:visible()) then return end
  local buf = popup:buf(PANE)
  local old, cur = state.rows, api.nvim_win_get_cursor(win)[1]

  state.width = api.nvim_win_get_width(win)
  local r = tree.render(pane_items(), state.width)
  local index, parent = {}, {}
  for i, item in ipairs(r.rows) do
    index[item.id] = i
    if item.expanded then
      for _, child in ipairs(item.children or {}) do parent[child.id] = item end
    end
  end
  state.rows, state.index, state.parent = r.rows, index, parent

  vim.bo[buf].modifiable = true
  api.nvim_buf_set_lines(buf, 0, -1, false, r.lines)
  vim.bo[buf].modifiable = false
  -- Marks feed the decoration provider (attached below, once): the next redraw
  -- paints only the visible rows, so render cost stops growing with the list.
  local spans = {}
  for _, m in ipairs(r.marks) do
    spans[m.row] = spans[m.row] or {}
    spans[m.row][#spans[m.row] + 1] = { m.col, m.end_col, m.hl }
  end
  state.spans = spans
  api.nvim_win_set_cursor(win, { cursor_line(old, cur), 0 })
end

local function current_item() return state.rows[api.nvim_win_get_cursor(0)[1]] end

-- The item's action payload, or nil for rows outside any repo (notices).
local function current_data()
  local item = current_item()
  return item and item.data.repo and item.data
end

local function set_expanded(item, expanded)
  state.ui.expanded[item.id] = expanded
  render()
end

-- The part of `group` an action on a row covers: the whole group for a repo
-- row, the row's own payload inside that group, nil for any other row.
local function scope(data, group)
  if data.kind == 'repo' then return workspace.group_data(data.repo, group) end
  if data.group == group then return data end
end

local function open_file(data)
  local repo, path = data.repo, data.paths[1]
  -- A collapsed untracked directory has nothing to open.
  if path:sub(-1) == '/' then return end
  local esc = vim.fn.fnameescape
  -- Leave the diffview tab (layout 2) so the file opens in the editor layout
  -- instead of inside one of the diff panes.
  diff.close()
  if #data.untracked > 0 then
    -- Diffview has nothing to compare an untracked file against.
    state.popup:run_in_editor(function() M._exec('edit ' .. esc(repo.path .. '/' .. path)) end)
    return
  end
  -- Interim until the diff view lands. Diffview globs `-C`, the selected file
  -- and path args (`[id]` would match `i`), so each is escaped; untracked
  -- files would otherwise be listed, and opened, before the selected one.
  local dir = vim.uv.fs_realpath(repo.path) or repo.path
  local args = { '-C' .. esc(dir), '--untracked-files=no', '--selected-file=' .. esc(dir .. '/' .. path) }
  if data.group == 'staged' then args[#args + 1] = '--cached' end
  vim.list_extend(args, { '--', esc(path) })
  diff.open(args, { hide_file_panel = true })
end

local function on_enter()
  local item = current_item()
  if not item then return end
  local data = item.data
  if data.kind == 'repo' then
    if state.ui.selected ~= data.repo.path then graph.set_repo(data.repo) end
    state.ui.selected = data.repo.path
    set_expanded(item, not item.expanded)
  elseif item.children then
    set_expanded(item, not item.expanded)
  elseif data.kind == 'file' then
    open_file(data)
  elseif data.kind == 'empty' and data.repo.error_detail then
    vim.notify(data.repo.error_detail, vim.log.levels.WARN)
  end
end

local function on_expand()
  local item = current_item()
  if not item then return end
  local changed = false
  if item.data.kind == 'repo' and state.ui.selected ~= item.data.repo.path then
    state.ui.selected, changed = item.data.repo.path, true
    graph.set_repo(item.data.repo)
  end
  if item.children and not item.expanded then
    state.ui.expanded[item.id], changed = true, true
  end
  if changed then render() end
end

local function on_collapse()
  local item = current_item()
  if not item then return end
  if item.children and item.expanded then
    set_expanded(item, false)
  elseif state.parent[item.id] then
    api.nvim_win_set_cursor(0, { state.index[state.parent[item.id].id], 0 })
  end
end

-- Stage takes only unstaged changes: a file in both groups must never have
-- its unreviewed part approved from its Staged row.
local function on_stage()
  local data = current_data()
  if not data then return end
  local s = scope(data, 'unstaged')
  if not s then
    if data.group == 'staged' then info('Already staged') end
    return
  end
  if #s.paths == 0 then return info(#data.repo.staged > 0 and 'Already staged' or 'Nothing to stage') end
  state.store:mutate('stage', data.repo, s.paths)
end

-- Unstage takes only staged changes, mirroring stage.
local function on_unstage()
  local data = current_data()
  if not data then return end
  local s = scope(data, 'staged')
  if not s then
    if data.group == 'unstaged' then info('Nothing staged here') end
    return
  end
  if #s.paths == 0 then return info('Nothing staged here') end
  state.store:mutate('unstage', data.repo, s.paths)
end

-- Discards unstaged changes only; staged ones must be unstaged first. Conflicted
-- files and submodule pointers are left out (restoring either fails or does
-- nothing), and so are untracked nested repos, which deletion refuses.
local function on_discard()
  local data = current_data()
  if not data then return end
  if data.group == 'staged' then return info(STAGED_NO_DISCARD) end
  local s = scope(data, 'unstaged')
  if not s then return end
  if data.kind == 'file' and #s.submodules > 0 then return info("Submodule changes can't be discarded here") end

  local keep = {}
  for _, list in ipairs({ s.untracked, s.unmerged, s.submodules }) do
    for _, p in ipairs(list) do keep[p] = true end
  end
  local tracked = vim.tbl_filter(function(p) return not keep[p] end, s.paths)
  local nested = {}
  for _, p in ipairs(s.nested) do nested[p] = true end
  local untracked = vim.tbl_filter(function(p) return not nested[p] end, s.untracked)
  -- Directory entries exist only past the untracked-file limit.
  local dirs = vim.tbl_filter(function(p) return p:sub(-1) == '/' end, untracked)
  local skipped = {}
  if #s.unmerged > 0 then skipped[#skipped + 1] = ('%d conflicted file(s) skipped'):format(#s.unmerged) end
  if #s.submodules > 0 then skipped[#skipped + 1] = ('%d submodule(s) skipped'):format(#s.submodules) end
  if #s.nested > 0 then skipped[#skipped + 1] = ('%d nested repo(s) skipped'):format(#s.nested) end

  if #tracked + #untracked == 0 then
    if #skipped > 0 then return info(table.concat(skipped, ', ')) end
    return info(#data.repo.staged > 0 and STAGED_NO_DISCARD or 'Nothing to discard')
  end
  local files, lines = #tracked + #untracked - #dirs, {}
  if files > 0 then
    lines[1] = ('Discard changes to %d file(s)?'):format(files)
    if #untracked > #dirs then lines[#lines + 1] = ('%d untracked file(s) will be deleted.'):format(#untracked - #dirs) end
    if #dirs > 0 then
      lines[#lines + 1] = ('%d untracked director(ies) will be deleted with everything in them (ignored files are kept).')
        :format(#dirs)
    end
  elseif #dirs == 1 then
    lines[1] = ('Delete untracked directory %s and everything in it (ignored files are kept)?')
      :format(workspace.display(dirs[1]))
  else
    lines[1] = ('Delete %d untracked directories and everything in them (ignored files are kept)?'):format(#dirs)
  end
  for _, note in ipairs(skipped) do lines[#lines + 1] = note .. '.' end
  if vim.fn.confirm(table.concat(lines, '\n'), '&Discard\n&Cancel', 2) ~= 1 then return end
  state.store:mutate('discard', data.repo, tracked, untracked)
end

local HELP_TITLE = { { ' keys ', 'KitPopupTitle' } }

local function map_keys(buf)
  local function map(lhs, fn) vim.keymap.set('n', lhs, fn, { buffer = buf, nowait = true, silent = true }) end
  map('<CR>', on_enter)
  map('<2-LeftMouse>', on_enter)
  map('l', on_expand)
  map('h', on_collapse)
  map('s', on_stage)
  map('u', on_unstage)
  map('x', on_discard)
  map('?', function() help.show(HELP_TITLE, HELP) end)
end

local function new_store(root)
  local store = require('gitdeck.store').new(state.client, root)
  graph.set_store(store)
  -- A replaced store's late results must neither draw nor re-arm its watchers.
  store:on_change(function()
    if store == state.store then render() end
  end)
  -- The graph pane re-requests when the selected repo's data moves; when that
  -- repo vanishes from the workspace, the selection clears.
  store:on_change(function()
    if store ~= state.store then return end
    if state.ui.selected then
      local found
      for _, r in ipairs(store:repos()) do
        if r.path == state.ui.selected then found = true break end
      end
      if not found then
        state.ui.selected = nil
        graph.set_repo(nil)
      end
    end
    graph.on_store_change(state.ui.selected)
  end)
  -- Idempotent, so running it on every change also covers repos that appear or vanish.
  store:on_change(function()
    if store ~= state.store then return end
    watch.sync(store:repos(), function(path) store:refresh_repo(path) end, function() store:refresh_all() end)
  end)
  return store
end

-- Creates the popup once; false when the native module is missing.
local function ensure()
  if state.popup then return true end
  local native = require('kit.native').load('gitdeck_native')
  if not native then return false end
  state.client = require('kit.bridge').attach(native)
  state.popup = require('kit.popup').new({
    panes = {
      {
        id = PANE,
        width = 50,
        filetype = 'gitdeck',
        title = function(focused)
          return { { ' \u{EA68} workspace ', focused and 'KitPopupTitle' or 'KitPopupTitleDim' } }
        end,
        hints = { { '⏎', 'open' }, { 's', 'stage' }, { 'u', 'unstage' }, { 'x', 'discard' }, { '?', 'help' } },
      },
      {
        id = 'graph',
        filetype = 'gitdeck-graph',
        title = function(focused)
          local hl = focused and 'KitPopupTitle' or 'KitPopupTitleDim'
          local repo = graph.repo()
          if not repo then return { { ' graph ', hl } } end
          return { { (' %s  %s '):format(repo.name, repo.branch or 'HEAD'), hl } }
        end,
        hints = { { '⏎', 'open' }, { 'c', 'compare' }, { 'y', 'yank hash' }, { 'a', 'all/branch' }, { '?', 'help' } },
      },
    },
  })
  vim.bo[state.popup:buf(PANE)].modifiable = false
  map_keys(state.popup:buf(PANE))
  -- NS was the extmark namespace; it now carries the provider's ephemeral marks.
  decor.attach(state.popup:buf(PANE), NS, function() return state.spans end)
  diff.attach(state.popup)
  graph.attach({ popup = state.popup, client = state.client, store = state.store })
  return true
end

---@param opts? { root?: string }
function M.setup(opts)
  -- Without a root, the popup follows the cwd at each show.
  state.root = (opts or {}).root
  require('kit.highlights').setup()
  require('gitdeck.highlights').setup()

  -- Autocmds act only once the popup has created the store.
  local group = api.nvim_create_augroup('gitdeck', { clear = true })
  -- The popup refreshes everything when it opens, so a hidden popup needs no
  -- refresh on focus or save. With many repos, that saves a `git status` each.
  local function popup_open() return state.popup and state.popup:visible() end
  api.nvim_create_autocmd('FocusGained', { group = group, callback = function()
    if state.store and popup_open() then state.store:refresh_all() end
  end })
  api.nvim_create_autocmd('BufWritePost', { group = group, callback = function(ev)
    if not state.store or not popup_open() then return end
    -- Repo paths are canonical (symlinks resolved); the buffer name may not be.
    local file = vim.uv.fs_realpath(ev.file) or vim.fn.fnamemodify(ev.file, ':p')
    local repo = state.store:repo_for_file(file)
    if repo then state.store:refresh_repo(repo.path) end
  end })
  api.nvim_create_autocmd('VimResized', { group = group, callback = function()
    -- After the popup's own relayout, which may have narrowed the panes.
    vim.schedule(function()
      local win = state.popup and state.popup:win(PANE)
      if win and state.popup:visible() and api.nvim_win_get_width(win) ~= state.width then render() end
      graph.render()
    end)
  end })
  api.nvim_create_autocmd('VimLeavePre', { group = group, callback = function() watch.stop() end })
end

function M.toggle()
  if not ensure() then return end
  if state.popup:visible() then
    state.popup:hide()
    return
  end
  local root = state.root or vim.fn.getcwd()
  if not (state.store and state.store.root == root) then
    -- Watchers are keyed by repo path, which the new root may share; rebuild them all.
    watch.stop()
    state.store = new_store(root)
  end
  state.popup:show()
  render()
  graph.render()
  state.store:refresh_all()
end

function M._popup() return state.popup end
function M._store() return state.store end

return M
