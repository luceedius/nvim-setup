-- Watches each repo's git metadata so changes made outside the editor (a
-- terminal `git add`, a checkout) reach the store without a manual refresh.
local uv = vim.uv

local M = {}

local DEBOUNCE_MS = 150
-- Names in `git_dir` that signal a state change; `refs/heads` accepts any name.
local GIT_DIR_NAMES = { index = true, HEAD = true, ['packed-refs'] = true, ORIG_HEAD = true, MERGE_HEAD = true }

---@class gitdeck.Watcher
---@field git_dir string
---@field events uv.uv_fs_event_t[]
---@field heads boolean whether `refs/heads` is being watched
---@field timer uv.uv_timer_t

---@type table<string, gitdeck.Watcher>
local watchers = {}

-- One refresh for a burst of vanished repos (`rm -rf` of several at once).
local vanish_timer ---@type uv.uv_timer_t|nil
local on_vanish ---@type fun()|nil

local function close_handle(h)
  if h and not h:is_closing() then h:close() end
end

local function close_watcher(path)
  local w = watchers[path]
  if not w then return end
  watchers[path] = nil
  w.timer:stop()
  close_handle(w.timer)
  for _, e in ipairs(w.events) do
    e:stop()
    close_handle(e)
  end
end

-- The repo's git dir is gone: stop watching it and rescan, so its row goes too.
local function vanished(path)
  close_watcher(path)
  if not on_vanish then return end
  vanish_timer = vanish_timer or uv.new_timer()
  vanish_timer:stop()
  vanish_timer:start(DEBOUNCE_MS, 0, vim.schedule_wrap(function()
    if on_vanish then on_vanish() end
  end))
end

-- Starts a non-recursive watch on `dir`; `relevant(name)` filters the events.
-- A nil name is treated as relevant, since macOS sometimes omits it.
local function start(path, w, dir, relevant, on_change)
  local ev = uv.new_fs_event()
  local ok = ev and ev:start(dir, {}, function(err, name)
    if err then return vanished(path) end
    if name and not relevant(vim.fs.basename(name)) then return end
    w.timer:stop()
    w.timer:start(DEBOUNCE_MS, 0, vim.schedule_wrap(function()
      if watchers[path] ~= w then return end
      if not uv.fs_stat(w.git_dir) then return vanished(path) end
      on_change(path)
    end))
  end)
  if not ok then
    close_handle(ev)
    return false
  end
  w.events[#w.events + 1] = ev
  return true
end

local function not_lock(name) return not vim.endswith(name, '.lock') end

---@param repos { path: string, git_dir: string }[]
---@param on_change fun(repo_path: string)
---@param vanish? fun() called, debounced, after watched git dirs disappear
function M.sync(repos, on_change, vanish)
  on_vanish = vanish
  local wanted = {}
  for _, r in ipairs(repos) do wanted[r.path] = r end
  for path, w in pairs(watchers) do
    if not wanted[path] or wanted[path].git_dir ~= w.git_dir then close_watcher(path) end
  end
  for path, r in pairs(wanted) do
    local w = watchers[path]
    if not w then
      w = { git_dir = r.git_dir, events = {}, heads = false, timer = uv.new_timer() }
      if start(path, w, r.git_dir, function(name) return GIT_DIR_NAMES[name] end, on_change) then
        watchers[path] = w
      else
        close_handle(w.timer)
        w = nil
      end
    end
    -- A fresh repo has no `refs/heads` until its first commit; later syncs add it.
    if w and not w.heads then
      w.heads = start(path, w, r.git_dir .. '/refs/heads', not_lock, on_change)
    end
  end
end

function M.stop()
  for _, path in ipairs(vim.tbl_keys(watchers)) do close_watcher(path) end
  if vanish_timer then vanish_timer:stop() end
end

-- Test hook: number of live fs_event handles.
function M._count()
  local n = 0
  for _, w in pairs(watchers) do n = n + #w.events end
  return n
end

return M
