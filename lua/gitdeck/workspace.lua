local tree = require('kit.tree')

local M = {}

local ICON_REPO = '\u{EA62}'
local ICON_BRANCH = '\u{E725}'
local ICON_DIR_OPEN, ICON_DIR_CLOSED = '\u{E5FE}', '\u{E5FF}'
local ICON_FILE_FALLBACK = '\u{EA7B}'
local ICON_SUBMODULE = '\u{F414}'
local SEP = { '  ' }
-- Cells of a repo name a long branch label must leave visible.
local REPO_NAME_MIN = 12

local SUBMODULE_TEXT = {
  new_commits = 'new commits',
  modified_content = 'modified content',
  new_commits_and_modified_content = 'new commits, modified content',
}

local STATUS_HL = {
  M = 'GitdeckStatusM', A = 'GitdeckStatusA', D = 'GitdeckStatusD', U = 'GitdeckStatusU',
  R = 'GitdeckStatusR', ['!'] = 'GitdeckError',
}

-- A newline in a name would break the buffer line, a tab its alignment.
local CONTROL = { ['\n'] = '␤', ['\t'] = '␉' }
local function display(s)
  return (s:gsub('%c', function(c) return CONTROL[c] or '�' end))
end
M.display = display

local function pad_left(s, cells)
  return string.rep(' ', cells - vim.fn.strdisplaywidth(s)) .. s
end

-- Paths a stage/unstage action on this change must touch; a staged rename
-- needs both sides.
local function change_paths(change, group)
  if group == 'staged' and change.status == 'R' and change.orig_path then
    return { change.path, change.orig_path }
  end
  return { change.path }
end

-- An item's action payload. `paths` is what stage/unstage touch; the other
-- lists name the subsets that discard deletes (`untracked`) or must leave
-- alone (`unmerged`, `submodules`, and `nested` untracked repos).
local LISTS = { 'paths', 'untracked', 'unmerged', 'submodules', 'nested' }

local function new_data(kind, repo, group)
  return { kind = kind, repo = repo, group = group, paths = {}, untracked = {}, unmerged = {}, submodules = {}, nested = {} }
end

local function change_data(change, group, repo)
  local data = new_data('file', repo, group)
  data.paths = change_paths(change, group)
  if change.status == 'U' then data.untracked = { change.path } end
  if change.status == '!' then data.unmerged = { change.path } end
  if change.submodule then data.submodules = { change.path } end
  if change.nested_repo then data.nested = { change.path } end
  return data
end

local function merge_data(into, from)
  into._seen = into._seen or {}
  for _, key in ipairs(LISTS) do
    local seen = into._seen[key] or {}
    into._seen[key] = seen
    for _, v in ipairs(from[key]) do
      if not seen[v] then
        seen[v] = true
        into[key][#into[key] + 1] = v
      end
    end
  end
end

local function strip_scratch(data) data._seen = nil end

--- The payload of a whole group of `repo`, as its group row carries it.
---@param group 'staged'|'unstaged'
function M.group_data(repo, group)
  local data = new_data('group', repo, group)
  for _, c in ipairs(group == 'staged' and repo.staged or repo.unstaged) do
    merge_data(data, change_data(c, group, repo))
  end
  strip_scratch(data)
  return data
end

local devicons -- the module, or false once loading it failed
local function file_icon(name, change)
  if change.submodule then return ICON_SUBMODULE, 'GitdeckDim' end
  -- Untracked directories are single entries only past the untracked-file limit.
  if name:sub(-1) == '/' then return ICON_DIR_CLOSED, 'GitdeckDirIcon' end
  if devicons == nil then
    local ok, mod = pcall(require, 'nvim-web-devicons')
    devicons = ok and mod or false
  end
  if devicons then
    local icon, hl = devicons.get_icon(name, name:match('%.([^./]+)$'), { default = true })
    if icon then return icon, hl end
  end
  return ICON_FILE_FALLBACK, 'GitdeckDim'
end

local function file_right(change)
  local right = {}
  -- Checked first: numstat reports a moved pointer as a one-line change.
  if change.submodule then
    right[#right + 1] = { SUBMODULE_TEXT[change.submodule], 'GitdeckDim' }
    right[#right + 1] = { '  ' }
  elseif change.added or change.removed then
    local a, d = change.added or 0, change.removed or 0
    local removed = '−' .. d
    right[#right + 1] = { pad_left('+' .. a, 4), a == 0 and 'GitdeckFaint' or 'GitdeckAdded' }
    -- A wide count still keeps a space after the added one (`+0 −1101`).
    right[#right + 1] = { pad_left(removed, math.max(4, vim.fn.strdisplaywidth(removed) + 1)),
      d == 0 and 'GitdeckFaint' or 'GitdeckRemoved' }
    right[#right + 1] = { '  ' }
  end
  right[#right + 1] = { change.status, STATUS_HL[change.status] or 'GitdeckDim' }
  return right
end

local function group_items(repo, group, label, hl, count_hl, ui)
  local changes = group == 'staged' and repo.staged or repo.unstaged
  local group_id = ('group:%s:%s'):format(repo.path, group)

  local file_counts = {}
  local function make_dir(name, dir, count)
    local item = {
      id = ('dir:%s:%s:%s'):format(repo.path, group, dir),
      label = display(name), label_hl = 'GitdeckDir', icon_hl = 'GitdeckDirIcon',
      data = new_data('dir', repo, group),
    }
    file_counts[item] = count
    return item
  end
  local function make_file(name, change)
    local icon, icon_hl = file_icon(name, change)
    return {
      id = ('file:%s:%s:%s'):format(repo.path, group, change.path),
      label = display(name), label_hl = 'GitdeckFile', icon = icon, icon_hl = icon_hl,
      right = file_right(change), data = change_data(change, group, repo),
    }
  end

  -- path_tree always builds directories expanded; apply the UI state and the
  -- aggregate payload afterwards, children first.
  local function finish(list)
    for _, item in ipairs(list) do
      if item.children then
        finish(item.children)
        for _, child in ipairs(item.children) do merge_data(item.data, child.data) end
        strip_scratch(item.data)
        item.expanded = ui.expanded[item.id] ~= false
        item.icon = item.expanded and ICON_DIR_OPEN or ICON_DIR_CLOSED
        if not item.expanded then
          local n = file_counts[item]
          item.right = { { n == 1 and '1 file' or n .. ' files', 'GitdeckDim' } }
        end
      end
    end
  end
  local children = tree.path_tree(changes, make_dir, make_file)
  finish(children)

  return {
    id = group_id, label = label, label_hl = hl,
    right = { { tostring(#changes), count_hl } },
    children = children, expanded = ui.expanded[group_id] ~= false,
    data = M.group_data(repo, group),
  }
end

local function repo_right(repo)
  if repo.error then return { { 'error', 'GitdeckError' } } end
  local chunks = {}
  local function add(text, hl, shrink)
    if #chunks > 0 then chunks[#chunks + 1] = SEP end
    chunks[#chunks + 1] = { text, hl, shrink = shrink }
  end
  if repo.detached then
    -- Submodules sit on a detached HEAD after every update; only a top-level repo is worth flagging.
    if not repo.parent then add('HEAD', 'GitdeckBranch') end
  elseif not repo.unborn and repo.branch and repo.branch ~= repo.default_branch then
    add(ICON_BRANCH .. ' ' .. display(repo.branch), 'GitdeckBranch', true)
  end
  if repo.ahead > 0 then add('↑' .. repo.ahead, 'GitdeckSync') end
  if repo.behind > 0 then add('↓' .. repo.behind, 'GitdeckSync') end
  local total = #repo.staged + #repo.unstaged
  if total > 0 then add(tostring(total), 'GitdeckCount') end
  return chunks
end

local function repo_item(repo, by_parent, ui)
  local id = 'repo:' .. repo.path
  local selected = ui.selected == repo.path
  local total = #repo.staged + #repo.unstaged
  local label_hl = selected and 'GitdeckRepoSelected' or total > 0 and 'GitdeckRepoDirty' or 'GitdeckRepoClean'
  local icon_hl = selected and 'GitdeckRepoSelected' or total > 0 and 'GitdeckRepoIconDirty' or 'GitdeckRepoIconClean'
  local expanded = ui.expanded[id]
  if expanded == nil then expanded = selected end

  -- Built only when shown: a collapsed repo with thousands of changes must cost one row.
  local children = {}
  if expanded then
    if repo.error then
      children[1] = {
        id = 'empty:' .. repo.path, label = display(repo.error), label_hl = 'GitdeckDim',
        data = new_data('empty', repo),
      }
    else
      if #repo.staged > 0 then
        children[#children + 1] = group_items(repo, 'staged', 'Staged', 'GitdeckStagedHeader', 'GitdeckStagedCount', ui)
      end
      if #repo.unstaged > 0 then
        children[#children + 1] = group_items(repo, 'unstaged', 'Changes', 'GitdeckChangesHeader', 'GitdeckChangesCount', ui)
      end
    end
    for _, sub in ipairs(by_parent[repo.path] or {}) do
      children[#children + 1] = repo_item(sub, by_parent, ui)
    end
    if #children == 0 then
      children[1] = {
        id = 'empty:' .. repo.path, label = 'Working tree clean', label_hl = 'GitdeckDim',
        data = new_data('empty', repo),
      }
    end
  end

  return {
    id = id, label = display(repo.name), label_hl = label_hl, icon = ICON_REPO, icon_hl = icon_hl,
    label_min = REPO_NAME_MIN, right = repo_right(repo), children = children, expanded = expanded,
    data = new_data('repo', repo),
  }
end

---@param repos table[]  Repo tables, already ordered; submodules follow their parent
---@param ui { expanded: table<string, boolean>, selected?: string }
---@return kit.TreeItem[]
function M.items(repos, ui)
  local known, by_parent = {}, {}
  for _, r in ipairs(repos) do known[r.path] = true end
  for _, r in ipairs(repos) do
    local key = r.parent and known[r.parent] and r.parent or false
    by_parent[key] = by_parent[key] or {}
    table.insert(by_parent[key], r)
  end
  return vim.tbl_map(function(r) return repo_item(r, by_parent, ui) end, by_parent[false] or {})
end

return M
